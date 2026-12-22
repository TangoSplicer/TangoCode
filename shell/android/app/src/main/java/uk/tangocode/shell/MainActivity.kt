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
// busy instead of queueing without bound. Buttons always run.
class MainActivity : AppCompatActivity() {
    private lateinit var webView: WebView
    private val worker = Executors.newSingleThreadExecutor()
    private val lock = Any()
    private var inFlight = 0
    @Volatile private var destroyed = false
    private var pendingFrameMs = 0
    private var pendingDrag: String? = null
    private var consentQueued = false
    private var suppressCoalescible = false

    external fun nativeStart(filesDir: String): String?
    external fun nativeTap(label: String): String?

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        webView = WebView(this)
        webView.settings.javaScriptEnabled = true
        webView.addJavascriptInterface(TapBridge(), "Tango")
        setContentView(webView)
        // Instant loading page; the meta-circular session start
        // happens off the UI thread and replaces it when ready.
        webView.loadDataWithBaseURL(
            null,
            "<!doctype html><meta name=viewport content='width=device-width,initial-scale=1'>" +
                "<title>Emberfall</title><h1>Emberfall</h1>" +
                "<p id=status>Loading Emberfall...</p><p>Tap Start when the game appears.</p>",
            "text/html", "utf-8", null
        )
        worker.execute {
            val filesDirPath = applicationContext.filesDir.absolutePath
            val html = try {
                nativeStart(filesDirPath) ?: "<h1>Emberfall</h1><p>Something went wrong</p>"
            } catch (e: Throwable) {
                "<h1>Emberfall</h1><p>Something went wrong</p>"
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
        webView.removeJavascriptInterface("Tango")
        webView.destroy()
        worker.shutdownNow()
        super.onDestroy()
    }

    private fun isCoalescible(label: String): Boolean =
        label == "frame" || label.startsWith("frame:") || label.startsWith("drag:")

    // Called on the bridge thread; never blocks it or the UI.
    private fun submitTap(label: String) {
        if (destroyed) return
        synchronized(lock) {
            if (label.startsWith("consent:")) {
                if (consentQueued) return
                consentQueued = true
                suppressCoalescible = true
                pendingFrameMs = 0
                pendingDrag = null
            }
            if (label == "start") suppressCoalescible = false
            if (suppressCoalescible && isCoalescible(label)) return
            if (inFlight > 0 && isCoalescible(label)) {
                // Latest wins; stale frames/drags are dropped,
                // not queued behind a slow tap.
                if (label.startsWith("frame")) pendingFrameMs = minOf(100, pendingFrameMs + (label.removePrefix("frame:").toIntOrNull() ?: 16)) else pendingDrag = label
                return
            }
            // A real button press drops stale coalesced
            // frame/drag work so it runs next, not after it.
            pendingFrameMs = 0
            pendingDrag = null
            inFlight++
        }
        try {
            worker.execute { runTap(label) }
        } catch (e: Exception) {
            synchronized(lock) { inFlight-- }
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
        // Drain one coalesced tap, frame before drag (1.4.2).
        val next: String?
        synchronized(lock) {
            if (label.startsWith("consent:")) consentQueued = false
            // A coalesced tap takes over this tap's in-flight
            // slot; only decrement when nothing replaces it.
            // Queued buttons keep inFlight > 0, so frame/drag
            // keep coalescing until the queue truly drains.
            // 1.4.2: frame first. Drag-first starved the ball:
            // a continuous drag always had a pending drag, so
            // frames never ran. The unchosen drag stays pending
            // and drains after the frame, so they alternate.
            next = if (pendingFrameMs > 0) "frame:$pendingFrameMs" else pendingDrag
            if (pendingFrameMs > 0) pendingFrameMs = 0 else pendingDrag = null
            if (next == null) inFlight--
        }
        if (next != null) {
            try {
                worker.execute { runTap(next) }
            } catch (e: Exception) {
                synchronized(lock) { inFlight-- }
            }
        }
    }

    inner class TapBridge {
        @JavascriptInterface
        fun tap(label: String) {
            submitTap(label)
        }
    }

    companion object {
        init {
            System.loadLibrary("tango_shell")
        }
    }
}
