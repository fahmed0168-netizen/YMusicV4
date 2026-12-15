package io.ymusic.android

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.player.Player

@Composable
internal fun PhoneFollowDialog(publisher: PhoneFollowPublisher, player: Player, dismiss: () -> Unit) {
    var code by remember { mutableStateOf("") }
    val status by publisher.status.collectAsStateWithLifecycle()
    val started by publisher.started.collectAsStateWithLifecycle()
    AlertDialog(
        onDismissRequest = dismiss,
        title = { Text("Link to PC") },
        text = {
            Column {
                Text("On a PC on the same Wi-Fi, open Settings > Phone Follow and start pairing. Enter its address and code here.")
                if (!started) {
                    OutlinedTextField(
                        value = code,
                        onValueChange = { code = it.take(80) },
                        label = { Text("Address and pairing code") },
                        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false),
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                Text(status)
            }
        },
        confirmButton = {
            if (started) TextButton(onClick = publisher::disconnect) { Text("Disconnect") }
            else TextButton(enabled = code.isNotBlank(), onClick = { publisher.connect(code, player); code = "" }) { Text("Link") }
        },
        dismissButton = { TextButton(onClick = dismiss) { Text("Close") } },
    )
}
