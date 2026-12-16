package app.ergo.designer

import android.graphics.Color
import android.os.Bundle
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  // 웹이 알려 준 테마 바탕색 — 상태 표시줄·아래 막대 뒤 틈이 앱 테마를 따르게 한다(노트 MainActivity 와 같은 다리, R0688·R0748 결함 찾기 1회차). 처음엔 어둡게(web/theme.css 의 창 바탕 #0c0d11)
  private var barBg: Int = 0xFF0C0D11.toInt()
  private var barDark: Boolean = true

  override fun onCreate(savedInstanceState: Bundle?) {
    applyBars()
    super.onCreate(savedInstanceState)
    window.decorView.setBackgroundColor(barBg)
    // 안전 영역 — 안드로이드 36 은 화면 가장자리까지 그려 웹뷰의 env(safe-area-inset-*) 를 믿을 수 없어 여기서 여백으로 준다(노트 MainActivity 와 같은 방식)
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
  // 밝게 판의 두 번째 값(darkScrim)은 어두운 아이콘을 못 쓰는 안드로이드(내비 막대는 API 26 미만)에서만 쓰인다 — 투명으로 두면 흰 아이콘이 밝은 바탕에 놓여 안 보인다(결함 찾기 2회차 5번). 반투명 어두운 색으로 받쳐 아이콘이 보이게 한다
  private fun applyBars() {
    val style = if (barDark) SystemBarStyle.dark(Color.TRANSPARENT) else SystemBarStyle.light(Color.TRANSPARENT, Color.argb(0x80, 0x1b, 0x1b, 0x1b))
    enableEdgeToEdge(statusBarStyle = style, navigationBarStyle = style)
  }

  override fun onWebViewCreate(webView: WebView) {
    // 웹 → 앱 한 방향: 테마가 바뀔 때 바탕색을 넘긴다. 받는 값은 #RRGGBB 와 어두운지 여부뿐이라 다른 일은 못 한다(모든 iframe 이 부를 수 있어도 막대 색만 바뀐다)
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
    // 뒤로 가기(R0748 폰 2단계, docs/연동.md §21) — TauriActivity 는 뒤로 가기를 웹에 맡기지 않아(handleBackNavigation=false) 누르면 바로 앱이 꺼졌다.
    // 웹의 껍데기(phone.js)가 `window.__phoneBack()` 으로 순서를 정한다: 열린 대화상자·메뉴 닫기 → 앱 안쪽 뒤로 → 앞서 보던 탭 → 첫 탭이면 '한 번 더 누르면 종료' 안내.
    // true 면 웹이 처리한 것이고, false 거나 답이 없으면(웹이 아직 안 떴다·오류) 시스템 기본 동작(루트 화면이라 앱 끝냄·뒤로 보냄)을 그대로 한다.
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        webView.evaluateJavascript("(function(){try{return !!window.__phoneBack&&window.__phoneBack()===true}catch(e){return false}})()") { r ->
          if (r != "true") {
            isEnabled = false
            onBackPressedDispatcher.onBackPressed()
            isEnabled = true
          }
        }
      }
    })
  }
}
