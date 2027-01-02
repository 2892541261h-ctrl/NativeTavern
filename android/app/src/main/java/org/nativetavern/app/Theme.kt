package org.nativetavern.app

import android.app.Activity
import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import org.json.JSONObject

private val PaperColors = lightColorScheme(
    primary = Color(0xFF285B48), onPrimary = Color(0xFFFFFEFA),
    primaryContainer = Color(0xFFE5ECDF), onPrimaryContainer = Color(0xFF234D3D),
    secondary = Color(0xFF82623F), onSecondary = Color.White,
    secondaryContainer = Color(0xFFF0E8D9), onSecondaryContainer = Color(0xFF624728),
    background = Color(0xFFF8F7F2), onBackground = Color(0xFF26332C),
    surface = Color(0xFFF8F7F2), onSurface = Color(0xFF26332C),
    surfaceVariant = Color(0xFFEEEEE6), onSurfaceVariant = Color(0xFF667068),
    surfaceContainerLowest = Color(0xFFFFFEFA), surfaceContainerLow = Color(0xFFFFFEFA),
    surfaceContainer = Color(0xFFEEEEE6), surfaceContainerHigh = Color(0xFFE8EBE2),
    surfaceContainerHighest = Color(0xFFE0E5DB),
    outline = Color(0xFF818A7E), outlineVariant = Color(0xFFDCDFD5)
)

private val NightColors = darkColorScheme(
    primary = Color(0xFFB5CDA5), onPrimary = Color(0xFF1A2C1D),
    primaryContainer = Color(0xFF304333), onPrimaryContainer = Color(0xFFD6E8CD),
    secondary = Color(0xFFD3B68B), onSecondary = Color(0xFF392B18),
    secondaryContainer = Color(0xFF493D2B), onSecondaryContainer = Color(0xFFF3DFC0),
    background = Color(0xFF1B2720), onBackground = Color(0xFFE4EADF),
    surface = Color(0xFF1B2720), onSurface = Color(0xFFE4EADF),
    surfaceVariant = Color(0xFF29382C), onSurfaceVariant = Color(0xFFAFBBA9),
    surfaceContainerLowest = Color(0xFF172119), surfaceContainerLow = Color(0xFF223027),
    surfaceContainer = Color(0xFF29382C), surfaceContainerHigh = Color(0xFF304034),
    surfaceContainerHighest = Color(0xFF394B3C),
    outline = Color(0xFF82937C), outlineVariant = Color(0xFF3C4B3E)
)

internal val LocalReadingStyle = staticCompositionLocalOf {
    TextStyle(fontFamily = FontFamily.Serif, fontSize = 16.sp, lineHeight = 30.sp)
}

@Composable
internal fun NativeTavernTheme(settings: JSONObject, content: @Composable () -> Unit) {
    val dark = when (settings.str("theme")) {
        "深色" -> true
        "浅色" -> false
        else -> isSystemInDarkTheme()
    }
    val context = LocalContext.current
    val scheme = if (Build.VERSION.SDK_INT >= 31 && settings.optBoolean("dynamic", false)) {
        if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
    } else if (dark) NightColors else PaperColors
    val view = LocalView.current
    SideEffect {
        (context as? Activity)?.let { activity ->
            WindowCompat.getInsetsController(activity.window, view).apply {
                isAppearanceLightStatusBars = !dark
                isAppearanceLightNavigationBars = !dark
            }
        }
    }
    val type = Typography(
        headlineLarge = TextStyle(fontSize = 30.sp, lineHeight = 38.sp, fontWeight = FontWeight.SemiBold),
        headlineMedium = TextStyle(fontSize = 28.sp, lineHeight = 36.sp, fontWeight = FontWeight.SemiBold),
        headlineSmall = TextStyle(fontSize = 23.sp, lineHeight = 31.sp, fontWeight = FontWeight.SemiBold),
        titleLarge = TextStyle(fontSize = 20.sp, lineHeight = 28.sp, fontWeight = FontWeight.Medium),
        titleMedium = TextStyle(fontSize = 16.sp, lineHeight = 24.sp, fontWeight = FontWeight.Medium),
        titleSmall = TextStyle(fontSize = 14.sp, lineHeight = 22.sp, fontWeight = FontWeight.Medium),
        bodyLarge = TextStyle(fontSize = 16.sp, lineHeight = 26.sp),
        bodyMedium = TextStyle(fontSize = 14.sp, lineHeight = 23.sp),
        bodySmall = TextStyle(fontSize = 12.sp, lineHeight = 20.sp),
        labelLarge = TextStyle(fontSize = 13.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium),
        labelMedium = TextStyle(fontSize = 12.sp, lineHeight = 18.sp, fontWeight = FontWeight.Medium),
        labelSmall = TextStyle(fontSize = 11.sp, lineHeight = 16.sp, fontWeight = FontWeight.Medium)
    )
    val size = settings.optInt("font", 16).coerceIn(12, 28)
    val reading = TextStyle(
        fontFamily = if (settings.str("reading_font") == "系统") FontFamily.SansSerif else FontFamily.Serif,
        fontSize = size.sp, lineHeight = (size * 1.9f).sp, letterSpacing = 0.1.sp
    )
    CompositionLocalProvider(LocalReadingStyle provides reading) {
        MaterialTheme(colorScheme = scheme, typography = type,
            shapes = Shapes(small = RoundedCornerShape(8.dp), medium = RoundedCornerShape(12.dp),
                large = RoundedCornerShape(18.dp), extraLarge = RoundedCornerShape(22.dp)), content = content)
    }
}
