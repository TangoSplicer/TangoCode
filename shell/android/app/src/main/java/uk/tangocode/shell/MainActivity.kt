package uk.tangocode.shell

import android.annotation.SuppressLint
import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.appcompat.app.AppCompatActivity
import java.util.concurrent.Executors

// Own minimal Android host (0.97.0, ADR 0020). wry/tao JNI IPC
// panicked in a function that cannot unwind on tap, so Android
// uses no wry/tao: this activity owns a WebView, the page calls
// Tango.tap(label), and nativeTap runs the TangoCode session.
//
// 1.4.1 responsiveness fix: native work NEVER runs on the UI
// thread. Since the 1.4.0 switch-over a tap runs the program
// meta-circularly (TangoCode interpreting TangoCode), so one
// tap can take far longer than a frame. Running that on the UI
// thread (as before) froze load, buttons and drag, queued a
// 50ms frame tap behind every slow tap, and ended in an ANR /
// crash. Now: a loading page shows immediately, nativeStart
// and every nativeTap run on one background thread (session
// order preserved), only evaluateJavascript hops back to the
// UI thread, and frame/drag taps coalesce latest-only while
// busy instead of queueing without bound.
//
// 1.12.0 input coalescing (Jason: repeated taps one direction
// slowed input): the executor queue itself is no longer the
// button queue. Buttons wait in a bounded in-memory queue
// mirroring the page JS queue (same rules, same cap): a
// duplicate pending down:/up: is dropped, a pending opposite
// cancels the pair (a queued tap-and-release that no frame
// saw yet is a no-op), profile:/import: keep only the latest
// value, and non-protected buttons cap at MAX_PENDING_BUTTONS.
// Held multi-touch survives: down:left and down:jump are
// distinct entries, and up: releases are never cap-dropped,
// so a held control can never stick. Consent/delete/start/
// pause are never cap- or coalesce-dropped; consent/delete
// queue once and clear stale frame/drag/button work (a queued
// start/pause is kept and runs after the restart). Buttons no
// longer clear the pending frame: the drain rotates
// buttons/frame/drag so no lane starves another. The loading
// and error pages use BuildConfig.TANGO_LABEL (the per-game
// -PtangoLabel CI passes), never a hardcoded game name.
class MainActivity : AppCompatActivity() {
    private lateinit var webView: WebView
    private val worker = Executors.newSingleThreadExecutor()
    private val lock = Any()
    @Volatile private var destroyed = false
    private var busy = false
    private val pendingButtons = ArrayDeque<String>()
    private var pendingFrameMs = 0
    private var pendingDrag: String? = null
    // Rotation cursor for the drain: 0 buttons, 1 frame,
    // 2 drag. Starts at drag so buttons serve first.
    private var lastServed = 2
    private var restartQueued = false
    private var suppressCoalescible = false

    external fun nativeStart(filesDir: String): String?
    external fun nativeTap(label: String): String?

    private fun gameLabel(): String =
        BuildConfig.TANGO_LABEL
            .replace("&", "&amp;")
            .replace("<", "&lt;")
            .replace(">", "&gt;")

    private fun errorPage(): String =
        "<h1>${gameLabel()}</h1><p>Something went wrong</p>"

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        webView = WebView(this)
        webView.settings.javaScriptEnabled = true
        webView.addJavascriptInterface(TapBridge(), "Tango")
        setContentView(webView)
        // Instant loading page; the meta-circular session start
        // happens off the UI thread and replaces it when ready.
        val label = gameLabel()
        webView.loadDataWithBaseURL(
            null,
            "<!doctype html><meta name=viewport content='width=device-width,initial-scale=1'>" +
                "<title>$label</title><h1>$label</h1>" +
                "<p id=status>Loading $label...</p><p>Tap Start when the game appears.</p>",
            "text/html", "utf-8", null
        )
        worker.execute {
            val filesDirPath = applicationContext.filesDir.absolutePath
            val html = try {
                nativeStart(filesDirPath) ?: errorPage()
            } catch (e: Throwable) {
                errorPage()
            }
            if (!destroyed) {
                runOnUiThread {
                    if (!destroyed) {
                        webView.loadDataWithBaseURL(null, html, "text/html", "utf-8", null)
                    }
                }
            }
        }
    }

    override fun onDestroy() {
        destroyed = true
        synchronized(lock) {
            pendingButtons.clear()
            pendingFrameMs = 0
            pendingDrag = null
        }
        webView.removeJavascriptInterface("Tango")
        webView.destroy()
        worker.shutdownNow()
        super.onDestroy()
    }

    private fun isCoalescible(label: String): Boolean =
        label == "frame" || label.startsWith("frame:") || label.startsWith("drag:")

    private fun isRestart(label: String): Boolean =
        label.startsWith("consent:") || label == "delete-data"

    private fun isProtected(label: String): Boolean =
        label == "start" || label == "pause" || isRestart(label)

    private fun opposite(label: String): String? = when {
        label.startsWith("down:") -> "up:" + label.removePrefix("down:")
        label.startsWith("up:") -> "down:" + label.removePrefix("up:")
        else -> null
    }

    // Enqueue under lock; false means coalesced/capped away.
    // Mirrors makeTapQueue in the page JS (shell/src/lib.rs).
    private fun enqueueLocked(label: String): Boolean {
        if (label == "frame" || label.startsWith("frame:")) {
            val ms = (label.removePrefix("frame:").toIntOrNull() ?: 16).coerceIn(0, 100)
            pendingFrameMs = minOf(100, pendingFrameMs + ms)
            return true
        }
        if (label.startsWith("drag:")) {
            pendingDrag = label
            return true
        }
        val opp = opposite(label)
        if (opp != null) {
            if (pendingButtons.remove(opp)) return false
            if (pendingButtons.contains(label)) return false
        }
        if (label.startsWith("profile:") || label.startsWith("import:")) {
            val prefix = label.substring(0, label.indexOf(':') + 1)
            pendingButtons.removeAll { it.startsWith(prefix) }
        }
        // Consent/delete queue once: a second restart tap
        // while one is pending or running is dropped.
        if (isRestart(label) && pendingButtons.any { isRestart(it) }) return false
        if (!isProtected(label) && !label.startsWith("up:")) {
            val counted = pendingButtons.count {
                !isProtected(it) && !it.startsWith("up:")
            }
            if (counted >= MAX_PENDING_BUTTONS) return false
        }
        pendingButtons.addLast(label)
        return true
    }

    // Called on the bridge thread; never blocks it or the UI.
    private fun submitTap(label: String) {
        if (destroyed) return
        synchronized(lock) {
            if (isRestart(label)) {
                if (restartQueued) return
                restartQueued = true
                suppressCoalescible = true
                pendingFrameMs = 0
                pendingDrag = null
                // Stale held/save input must not cross the
                // restart; a queued start/pause still runs,
                // after it.
                pendingButtons.retainAll { it == "start" || it == "pause" }
            }
            if (label == "start") suppressCoalescible = false
            if (suppressCoalescible && isCoalescible(label)) return
            if (!enqueueLocked(label)) return
            if (busy) return
            busy = true
        }
        try {
            worker.execute { drain() }
        } catch (e: Exception) {
            synchronized(lock) {
                busy = false
                pendingButtons.clear()
                pendingFrameMs = 0
                pendingDrag = null
                restartQueued = false
            }
        }
    }

    // Next tap under lock, or null when drained. Restart taps
    // first, then start, then rotate buttons/frame/drag so a
    // stream of buttons cannot starve frames (and a pending
    // frame cannot starve a release or a drag).
    private fun pickLocked(): String? {
        if (destroyed) {
            pendingButtons.clear()
            pendingFrameMs = 0
            pendingDrag = null
            busy = false
            return null
        }
        val restart = pendingButtons.firstOrNull { isRestart(it) }
        if (restart != null) {
            pendingButtons.remove(restart)
            return restart
        }
        if (pendingButtons.remove("start")) return "start"
        if (suppressCoalescible) {
            // Frames/drags stay suppressed until start; drop
            // any that slipped in so they cannot stick pending.
            pendingFrameMs = 0
            pendingDrag = null
        }
        for (step in 1..3) {
            when ((lastServed + step) % 3) {
                0 -> if (pendingButtons.isNotEmpty()) {
                    lastServed = 0
                    return pendingButtons.removeFirst()
                }
                1 -> if (pendingFrameMs > 0 && !suppressCoalescible) {
                    lastServed = 1
                    val ms = pendingFrameMs
                    pendingFrameMs = 0
                    return "frame:$ms"
                }
                else -> if (pendingDrag != null && !suppressCoalescible) {
                    lastServed = 2
                    val drag = pendingDrag
                    pendingDrag = null
                    return drag
                }
            }
        }
        busy = false
        return null
    }

    // One drain task runs taps until the queues empty, so the
    // executor itself never holds more than this one task.
    private fun drain() {
        while (true) {
            val label = synchronized(lock) { pickLocked() } ?: return
            runTap(label)
            synchronized(lock) {
                if (isRestart(label)) restartQueued = false
                // A start kept across a restart also ends the
                // frame suppression when it executes.
                if (label == "start") suppressCoalescible = false
            }
        }
    }

    private fun runTap(label: String) {
        val script = try {
            nativeTap(label)
                ?: "document.getElementById('status').textContent='error';if(window.tangoAck){window.tangoAck()}"
        } catch (e: Throwable) {
            "document.getElementById('status').textContent='error';if(window.tangoAck){window.tangoAck()}"
        }
        if (!destroyed) {
            runOnUiThread { if (!destroyed) webView.evaluateJavascript(script, null) }
        }
    }

    inner class TapBridge {
        @JavascriptInterface
        fun tap(label: String) {
            submitTap(label)
        }
    }

    companion object {
        // Same cap as TAP_QUEUE_MAX in the page JS.
        private const val MAX_PENDING_BUTTONS = 8

        init {
            System.loadLibrary("tango_shell")
        }
    }
}
