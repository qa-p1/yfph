package io.github.qap1.yfph

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.accessibilityservice.GestureDescription.StrokeDescription
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.Point
import android.os.Build
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import io.flutter.plugin.common.MethodCall

/**
 * Touches this phone for the computer that shows its screen. The person switches it on in the
 * settings of Android. It reads nothing but the text field that is being typed in.
 */
class TouchService : AccessibilityService() {
    override fun onAccessibilityEvent(event: AccessibilityEvent?) = Unit
    override fun onInterrupt() = Unit

    override fun onServiceConnected() {
        running = this
    }

    override fun onDestroy() {
        if (running === this) running = null
        pointer(false, 0.0, 0.0)
        super.onDestroy()
    }

    private val size: Point
        get() = Point().also {
            val wm = getSystemService(WINDOW_SERVICE) as WindowManager
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val b = wm.maximumWindowMetrics.bounds
                it.set(b.width(), b.height())
            } else {
                @Suppress("DEPRECATION")
                wm.defaultDisplay.getRealSize(it)
            }
        }

    // One finger. While it moves, Android gets the way in short pieces, each after the one before.
    private var last: StrokeDescription? = null
    private val way = ArrayDeque<Pair<Float, Float>>()
    private var at = 0f to 0f
    private var down = false
    private var busy = false

    /** `do` is down, move, up or tap, `x` and `y` go from 0 to 1. */
    fun touch(call: MethodCall): Boolean {
        val s = size
        val x = ((call.argument<Double>("x") ?: 0.0).coerceIn(0.0, 1.0) * (s.x - 1)).toFloat()
        val y = ((call.argument<Double>("y") ?: 0.0).coerceIn(0.0, 1.0) * (s.y - 1)).toFloat()
        when (call.argument<String>("do")) {
            "down" -> {
                way.clear()
                way.add(x to y)
                at = x to y
                down = true
                if (!busy) next()
            }
            "move" -> if (down) {
                way.add(x to y)
                if (!busy) next()
            }
            "up" -> if (down) {
                way.add(x to y)
                down = false
                if (!busy) next()
            }
            else -> return false
        }
        return true
    }

    private fun next() {
        val first = last == null
        if (way.isEmpty() && (down || first)) {
            // Resting: the next move goes on from here.
            busy = false
            return
        }
        val path = Path()
        path.moveTo(at.first, at.second)
        while (way.isNotEmpty()) {
            at = way.removeFirst()
            path.lineTo(at.first, at.second)
        }
        val more = down
        val took = if (first) 20L else 30L
        val old = last
        val stroke = when {
            Build.VERSION.SDK_INT < Build.VERSION_CODES.O -> StrokeDescription(path, 0, took)
            old == null -> StrokeDescription(path, 0, took, more)
            else -> old.continueStroke(path, 0, took, more)
        }
        last = stroke.takeIf { more && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O }
        busy = true
        val sent = dispatchGesture(
            GestureDescription.Builder().addStroke(stroke).build(),
            object : GestureResultCallback() {
                override fun onCompleted(g: GestureDescription?) = went()
                override fun onCancelled(g: GestureDescription?) {
                    last = null
                    went()
                }
            },
            null,
        )
        if (!sent) {
            last = null
            busy = false
        }
    }

    private fun went() {
        busy = false
        if (way.isNotEmpty() || (!down && last != null)) next()
    }

    fun key(name: String): Boolean = when (name) {
        "back" -> performGlobalAction(GLOBAL_ACTION_BACK)
        "home" -> performGlobalAction(GLOBAL_ACTION_HOME)
        "recents" -> performGlobalAction(GLOBAL_ACTION_RECENTS)
        "notes" -> performGlobalAction(GLOBAL_ACTION_NOTIFICATIONS)
        "lock" -> Build.VERSION.SDK_INT >= Build.VERSION_CODES.P && performGlobalAction(GLOBAL_ACTION_LOCK_SCREEN)
        "enter" -> enter()
        "delete_next" -> edit { text, from, to ->
            text.removeRange(from, if (from == to) minOf(text.length, to + 1) else to) to from
        }
        "left" -> cursor { from, to, _ -> if (from == to) maxOf(0, from - 1) else from }
        "right" -> cursor { from, to, end -> if (from == to) minOf(end, to + 1) else to }
        "all" -> field()?.let { f ->
            select(f, 0, f.text?.length ?: 0)
        } ?: false
        "copy" -> field()?.performAction(AccessibilityNodeInfo.ACTION_COPY) ?: false
        "cut" -> field()?.performAction(AccessibilityNodeInfo.ACTION_CUT) ?: false
        "paste" -> field()?.performAction(AccessibilityNodeInfo.ACTION_PASTE) ?: false
        "delete" -> edit { text, from, to ->
            val start = if (from == to) maxOf(0, from - 1) else from
            text.removeRange(start, to) to start
        }
        else -> false
    }

    /** Puts text where the cursor is. */
    fun type(s: String): Boolean = edit { text, from, to -> text.replaceRange(from, to, s) to from + s.length }

    private fun field(): AccessibilityNodeInfo? =
        rootInActiveWindow?.findFocus(AccessibilityNodeInfo.FOCUS_INPUT)?.takeIf { it.isEditable }

    private fun enter(): Boolean {
        val f = field() ?: return false
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R &&
            f.performAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_IME_ENTER.id)
        ) {
            return true
        }
        return type("\n")
    }

    private fun edit(change: (text: String, from: Int, to: Int) -> Pair<String, Int>): Boolean {
        val f = field() ?: return false
        val hint = Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && f.isShowingHintText
        val text = if (hint) "" else f.text?.toString().orEmpty()
        val a = f.textSelectionStart.takeIf { it in 0..text.length } ?: text.length
        val b = f.textSelectionEnd.takeIf { it in 0..text.length } ?: text.length
        val (now, cursor) = change(text, minOf(a, b), maxOf(a, b))
        val put = Bundle().apply {
            putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, now)
        }
        if (!f.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, put)) return false
        val sel = Bundle().apply {
            putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, cursor)
            putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, cursor)
        }
        f.performAction(AccessibilityNodeInfo.ACTION_SET_SELECTION, sel)
        return true
    }

    private fun select(f: AccessibilityNodeInfo, from: Int, to: Int): Boolean = f.performAction(
        AccessibilityNodeInfo.ACTION_SET_SELECTION,
        Bundle().apply {
            putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT, from)
            putInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT, to)
        },
    )

    private fun cursor(go: (from: Int, to: Int, end: Int) -> Int): Boolean {
        val f = field() ?: return false
        val end = f.text?.length ?: 0
        val a = f.textSelectionStart.coerceIn(0, end)
        val b = f.textSelectionEnd.coerceIn(0, end)
        val at = go(minOf(a, b), maxOf(a, b), end)
        return select(f, at, at)
    }

    private var arrow: Arrow? = null

    /** The pointer of the computer that leads this phone, drawn above everything. Touches go through it. */
    fun pointer(on: Boolean, x: Double, y: Double) {
        val wm = getSystemService(WINDOW_SERVICE) as WindowManager
        if (!on) {
            arrow?.let { runCatching { wm.removeView(it) } }
            arrow = null
            return
        }
        val s = size
        val side = (28 * resources.displayMetrics.density).toInt()
        val at = WindowManager.LayoutParams(
            side,
            side,
            WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE or
                WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS or
                WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
            PixelFormat.TRANSLUCENT,
        ).apply {
            gravity = Gravity.TOP or Gravity.LEFT
            this.x = (x.coerceIn(0.0, 1.0) * (s.x - 1)).toInt()
            this.y = (y.coerceIn(0.0, 1.0) * (s.y - 1)).toInt()
        }
        val now = arrow
        if (now == null) {
            arrow = Arrow(this).also { v -> runCatching { wm.addView(v, at) }.onFailure { arrow = null } }
        } else {
            wm.updateViewLayout(now, at)
        }
    }

    /** An arrow like the one of a computer, with an edge that shows on every ground. */
    private class Arrow(context: Context) : View(context) {
        private val way = Path()
        private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.BLACK }
        private val edge = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.WHITE
            style = Paint.Style.STROKE
            strokeJoin = Paint.Join.ROUND
            strokeWidth = 2 * resources.displayMetrics.density
        }

        override fun onDraw(c: Canvas) {
            val u = width / 28f
            way.rewind()
            way.moveTo(2 * u, 2 * u)
            for ((x, y) in listOf(2f to 20f, 7f to 16f, 10f to 23f, 14f to 21f, 11f to 14f, 17f to 14f)) {
                way.lineTo(x * u, y * u)
            }
            way.close()
            c.drawPath(way, edge)
            c.drawPath(way, fill)
        }
    }

    companion object {
        @Volatile
        var running: TouchService? = null
            private set
    }
}
