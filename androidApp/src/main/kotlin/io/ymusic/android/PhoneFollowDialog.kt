package io.ymusic.android

import android.content.ClipboardManager
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.player.Player
import kotlinx.coroutines.launch

@Composable
internal fun PhoneFollowDialog(
    publisher: PhoneFollowPublisher,
    player: Player,
    scanCode: suspend () -> String?,
    dismiss: () -> Unit,
) {
    var address by remember { mutableStateOf("") }
    var key by remember { mutableStateOf("") }
    var manual by remember { mutableStateOf(false) }
    var notice by remember { mutableStateOf<String?>(null) }
    val status by publisher.status.collectAsStateWithLifecycle()
    val started by publisher.started.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    AlertDialog(
        onDismissRequest = dismiss,
        title = { Text("Link to PC") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                Text("On the same Wi-Fi, open Settings > Phone Follow > Start pairing on your PC.")
                if (!started) {
                    TextButton(onClick = {
                        scope.launch {
                            val result = scanCode() ?: return@launch
                            if (!result.startsWith("ymf2://")) {
                                notice = "Scan the QR from Phone Follow on your PC."
                            } else {
                                notice = null
                                publisher.connect(result, player)
                            }
                        }
                    }) { Text("Scan QR") }
                    TextButton(onClick = {
                        val clipboard = context.getSystemService(ClipboardManager::class.java)
                        val clip = clipboard?.primaryClip
                        val body = if (clip != null && clip.itemCount > 0) clip.getItemAt(0).text?.toString() else null
                        val pairing = body?.trim()?.removePrefix("ymf2://")
                        val parts = pairing?.takeIf { it.length <= 65 }?.split('/', limit = 2)
                        if (parts?.size == 2) {
                            address = parts[0]
                            key = parts[1]
                            manual = true
                            notice = null
                        } else {
                            notice = "No pairing link on the clipboard. Scan the QR or enter the code."
                        }
                    }) { Text("Paste pairing link") }
                    TextButton(onClick = { manual = !manual; notice = null }) {
                        Text(if (manual) "Hide manual entry" else "Enter manually")
                    }
                    if (manual) {
                        OutlinedTextField(
                            value = address,
                            onValueChange = { address = it.take(24) },
                            label = { Text("PC address and port") },
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, autoCorrectEnabled = false),
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth(),
                        )
                        OutlinedTextField(
                            value = key,
                            onValueChange = { key = it.take(12) },
                            label = { Text("12-character code") },
                            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false),
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    notice?.let { Text(it) }
                }
                Text(status)
            }
        },
        confirmButton = {
            if (started) TextButton(onClick = publisher::disconnect) { Text("Disconnect") }
            else if (manual) TextButton(enabled = address.isNotBlank() && key.length == 12, onClick = {
                notice = null
                publisher.connect("${address.trim()}/$key", player)
            }) { Text("Link") }
        },
        dismissButton = { TextButton(onClick = dismiss) { Text("Close") } },
    )
}
