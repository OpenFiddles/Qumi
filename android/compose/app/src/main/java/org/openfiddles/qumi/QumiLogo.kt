package org.openfiddles.qumi

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.keyframes
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * Alyshia's Q-eye logo, animated — her art, not a redraw: this is
 * her exact Q-eye PNG (res/drawable/ic_launcher.png), shown on its
 * sky-blue background color. Bitmap on purpose: Compose
 * painterResource vector parsing of the sampled adaptive-icon
 * path is a launch-crash suspect on TCL (rc1 not launching).
 * Motion only: a springy jelly bounce
 * in, a gentle idle bob, and a periodic blink squash.
 */
@Composable
fun QumiLogo(size: Dp = 96.dp, modifier: Modifier = Modifier) {
    val entrance = remember { Animatable(0.6f) }
    LaunchedEffect(Unit) {
        entrance.animateTo(
            1f,
            spring(dampingRatio = 0.42f, stiffness = 260f),
        )
    }
    val transition = rememberInfiniteTransition(label = "qumi-logo")
    // Gentle idle bob (jelly, not mechanical).
    val bob by transition.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(1600),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "bob",
    )
    // Blink: mostly 1, quick squash every ~3.4 s.
    val blink by transition.animateFloat(
        initialValue = 1f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = keyframes {
                durationMillis = 3400
                1f at 0
                1f at 3050
                0.12f at 3180
                1f at 3340
                1f at 3400
            },
            repeatMode = RepeatMode.Restart,
        ),
        label = "blink",
    )
    Box(
        modifier
            .size(size)
            .background(Color(0xFFA8D8EA), RoundedCornerShape(size / 4))
            .padding(size / 10),
    ) {
        Image(
            painter = painterResource(R.drawable.ic_launcher),
            contentDescription = "Qumi Q-eye logo",
            modifier = Modifier
                .size(size)
                .graphicsLayer {
                    val s = entrance.value
                    scaleX = s * (1f + 0.02f * bob)
                    scaleY = s * blink * (1f - 0.02f * bob)
                    translationY = -4f * bob
                },
        )
    }
}
