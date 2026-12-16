package app.odyssey.notes

import android.graphics.Color
import android.os.Bundle
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  // 웹이 알려 준 테마 바탕색 — 상태 표시줄·아래 막대 뒤 틈이 앱 테마를 따르게 한다(R0688). 처음엔 딥 어둡게(web/css/theme.css 의 창 바탕 #0c0d11)
  private var barBg: Int = 0xFF0C0D11.toInt()
  private var barDark: Boolean = true

  override fun onCreate(savedInstanceState: Bundle?) {
    applyBars()
    super.onCreate(savedInstanceState)
    window.decorView.setBackgroundColor(barBg)
    // 안전 영역 — 상태 표시줄·아래 몸짓 막대·카메라 구멍·화상 키보드 만큼 화면을 안으로 들인다. 안드로이드 36 은 화면 가장자리까지 그려
    // 웹뷰의 env(safe-area-inset-*) 를 믿을 수 없어 여기서 여백으로 준다(웹은 안전 영역을 모른다)
    val content = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(content) { v, insets ->
      val b = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
      )
      v.setPadding(b.left, b.top, b.right, b.bottom)
      insets
    }
  }

  // 시스템 막대는 투명으로 두고 아이콘 색만 테마에 맞춘다(어둡게 판 → 밝은 아이콘, 밝게 판 → 어두운 아이콘)
  private fun applyBars() {
    val style = if (barDark) SystemBarStyle.dark(Color.TRANSPARENT) else SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
    enableEdgeToEdge(statusBarStyle = style, navigationBarStyle = style)
  }

  override fun onWebViewCreate(webView: WebView) {
    // 웹 → 앱 한 방향: 테마가 바뀔 때 바탕색을 넘긴다. 받는 값은 #RRGGBB 와 어두운지 여부뿐이라 다른 일은 못 한다
    webView.addJavascriptInterface(object {
      @JavascriptInterface
      fun setTheme(hex: String, dark: Boolean) {
        if (!Regex("#[0-9a-fA-F]{6}").matches(hex)) return
        val c = Color.parseColor(hex)
        runOnUiThread {
          barBg = c
          barDark = dark
          window.decorView.setBackgroundColor(c)
          applyBars()
        }
      }
    }, "ErgoAndroid")
  }
}
