package io.ymusic.ui

import androidx.compose.ui.unit.dp
import kotlin.test.Test
import kotlin.test.assertEquals

/**
 * Which Now Playing layout a window gets. Full screen must be the video alone in every orientation:
 * phones and tablets held sideways used to keep the landscape queue pane, so tapping full screen
 * looked like nothing happened (issue #407).
 */
class NowPlayingLayoutTest {

    @Test
    fun fullscreen_is_video_only_even_in_landscape() {
        assertEquals(NowPlayingLayout.VideoOnly, nowPlayingLayout(wide = true, width = 800.dp, queueShown = true, fullscreen = true))
        assertEquals(NowPlayingLayout.VideoOnly, nowPlayingLayout(wide = true, width = 800.dp, queueShown = false, fullscreen = true))
        assertEquals(NowPlayingLayout.VideoOnly, nowPlayingLayout(wide = true, width = 1280.dp, queueShown = true, fullscreen = true))
        assertEquals(NowPlayingLayout.VideoOnly, nowPlayingLayout(wide = false, width = 400.dp, queueShown = true, fullscreen = true))
    }

    @Test
    fun landscape_with_the_queue_is_the_split() {
        assertEquals(NowPlayingLayout.Split, nowPlayingLayout(wide = true, width = 800.dp, queueShown = true, fullscreen = false))
        assertEquals(NowPlayingLayout.Split, nowPlayingLayout(wide = true, width = 640.dp, queueShown = true, fullscreen = false))
    }

    @Test
    fun landscape_without_the_queue_is_video_only() {
        assertEquals(NowPlayingLayout.VideoOnly, nowPlayingLayout(wide = true, width = 800.dp, queueShown = false, fullscreen = false))
    }

    @Test
    fun portrait_and_narrow_landscape_stack() {
        assertEquals(NowPlayingLayout.Portrait, nowPlayingLayout(wide = false, width = 400.dp, queueShown = true, fullscreen = false))
        assertEquals(NowPlayingLayout.Portrait, nowPlayingLayout(wide = false, width = 400.dp, queueShown = false, fullscreen = false))
        // Wider than tall but too narrow for video and queue side by side: the stacked column.
        assertEquals(NowPlayingLayout.Portrait, nowPlayingLayout(wide = true, width = 500.dp, queueShown = true, fullscreen = false))
        assertEquals(NowPlayingLayout.Portrait, nowPlayingLayout(wide = true, width = 500.dp, queueShown = false, fullscreen = false))
    }
}
