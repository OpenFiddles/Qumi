package org.openfiddles.qumi

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context

/**
 * Puts Qumi's reply on the phone clipboard (issue #18). The text goes
 * in exactly as it is: nothing stripped, nothing added. The clipboard
 * is on the phone, so this works offline and needs no permission. When
 * the clipboard refuses, copy returns false and CopyState shows the
 * honest failed line.
 */
object ReplyClipboard {
    /** True only when Android's clipboard took the text. */
    fun copy(context: Context, text: String): Boolean {
        if (text.isBlank()) return false
        return try {
            val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                ?: return false
            cm.setPrimaryClip(ClipData.newPlainText("Qumi reply", text))
            true
        } catch (e: Exception) {
            false
        }
    }
}
