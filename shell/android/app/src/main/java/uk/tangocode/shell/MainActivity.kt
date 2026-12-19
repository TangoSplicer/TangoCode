package uk.tangocode.shell

import android.annotation.SuppressLint
import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.appcompat.app.AppCompatActivity

// Own minimal Android host (0.97.0, ADR 0020). wry/tao JNI IPC
// panicked in a function that cannot unwind on tap, so Android
// uses no wry/tao: this activity owns a WebView, the page calls
// Tango.tap(label), we hop to the UI thread, nativeTap runs the
// TangoCode session in Rust and returns a display script.
class MainActivity : AppCompatActivity() {
    private lateinit var webView: WebView

    external fun nativeStart(): String?
    external fun nativeTap(label: String): String?

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        webView = WebView(this)
        webView.settings.javaScriptEnabled = true
        webView.addJavascriptInterface(TapBridge(), "Tango")
        setContentView(webView)
        val html = try {
            nativeStart() ?: "<h1>Calculator</h1><p>Something went wrong</p>"
        } catch (e: Throwable) {
            "<h1>Calculator</h1><p>Something went wrong</p>"
        }
        webView.loadDataWithBaseURL(null, html, "text/html", "utf-8", null)
    }

    inner class TapBridge {
        @JavascriptInterface
        fun tap(label: String) {
            runOnUiThread {
                val script = try {
                    nativeTap(label) ?: "document.getElementById('status').textContent='error';"
                } catch (e: Throwable) {
                    "document.getElementById('status').textContent='error';"
                }
                webView.evaluateJavascript(script, null)
            }
        }
    }

    companion object {
        init {
            System.loadLibrary("tango_shell")
        }
    }
}
