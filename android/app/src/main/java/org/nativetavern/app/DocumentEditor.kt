package org.nativetavern.app

import android.text.InputType
import android.text.Layout
import android.view.Gravity
import android.view.View
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.ExtractedText
import android.view.inputmethod.ExtractedTextRequest
import android.widget.EditText
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView

internal const val LARGE_DOCUMENT_CHARS = 32 * 1024

// End batches at paragraph boundaries so that DynamicLayout only reflows
// newly appended paragraphs. A single long line must stay intact.
internal fun documentBatchEnd(text: String, start: Int): Int {
    val newline = text.indexOf('\n', start + 8192)
    return if (newline < 0) text.length else newline + 1
}

/**
 * EditText keeps one editable buffer and draws visible paragraphs when the
 * cursor blinks. A Compose field redraws the entire large card on this path.
 */
@Composable
internal fun DocumentEditor(initial: String, modifier: Modifier, onReady: (EditText) -> Unit) {
    val colors = MaterialTheme.colorScheme
    var focused by remember { mutableStateOf(false) }
    var view by remember { mutableStateOf<EditText?>(null) }
    var loaded by remember(view,initial) { mutableIntStateOf(0) }
    AndroidView(
        modifier = modifier.border(if (focused) 2.dp else 1.dp,
            if (focused) colors.primary else colors.outline, MaterialTheme.shapes.extraSmall)
            .padding(12.dp),
        factory = { context ->
            object : EditText(context) {
                // IME_FLAG_NO_EXTRACT_UI alone does not stop some keyboards
                // requesting the entire document over Binder (> 1 MiB).
                override fun extractText(request: ExtractedTextRequest, outText: ExtractedText) = false
            }.apply {
                background = null
                setPadding(0,0,0,0)
                gravity = Gravity.TOP or Gravity.START
                inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or
                    InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
                imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
                importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
                isSaveEnabled = false
                isEnabled = false
                hyphenationFrequency = Layout.HYPHENATION_FREQUENCY_NONE
                isVerticalScrollBarEnabled = true
                textSize = 16f
                setOnFocusChangeListener { _, hasFocus -> focused = hasFocus }
                view = this
            }
        },
        update = {
            it.setTextColor(colors.onSurface.toArgb())
            it.highlightColor = colors.primary.copy(alpha = 0.35f).toArgb()
        }
    )
    if (loaded < initial.length) {
        LinearProgressIndicator(progress = { loaded.toFloat() / initial.length }, modifier = Modifier.fillMaxWidth())
    }
    // Only hand the buffer to the save button once it is complete. Closing
    // this dialog cancels the effect without changing the parent draft.
    LaunchedEffect(view,initial) {
        val editor = view ?: return@LaunchedEffect
        val buffer = editor.text
        while (loaded < initial.length) {
            withFrameNanos { }
            val end = documentBatchEnd(initial,loaded)
            buffer.append(initial,loaded,end)
            editor.setSelection(0)
            loaded = end
        }
        editor.isEnabled = true
        onReady(editor)
    }
}
