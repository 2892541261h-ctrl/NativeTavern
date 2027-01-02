package org.nativetavern.app

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

@Composable
internal fun Section(title: String, detail: String = "", content: @Composable ColumnScope.() -> Unit) {
    Card(Modifier.fillMaxWidth(),shape = RoundedCornerShape(20.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow)) {
        Column(Modifier.padding(16.dp),verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(title,style = MaterialTheme.typography.titleMedium,fontWeight = FontWeight.Bold)
            if (detail.isNotBlank()) Hint(detail)
            content()
        }
    }
}

@Composable
internal fun Hint(text: String) {
    Text(text,style = MaterialTheme.typography.bodySmall,color = MaterialTheme.colorScheme.onSurfaceVariant)
}
@Composable
internal fun Tools(content: @Composable RowScope.() -> Unit) {
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
        horizontalArrangement = Arrangement.spacedBy(8.dp),verticalAlignment = Alignment.CenterVertically,content = content)
}
@Composable
internal fun Action(label: String, enabled: Boolean = true, onClick: () -> Unit) {
    OutlinedButton(onClick = onClick,enabled = enabled) { Text(label) }
}
@Composable
internal fun Page(content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),content = content)
}
@Composable
internal fun Field(label: String, value: String, change: (String) -> Unit) {
    OutlinedTextField(value,change,Modifier.fillMaxWidth(),label = { Text(label) },maxLines = 8)
}
@Composable
internal fun Confirm(title: String, text: String, dismiss: () -> Unit, accept: () -> Unit) {
    AlertDialog(onDismissRequest = dismiss,title = { Text(title) },text = { Text(text) },
        confirmButton = { Button(onClick = { dismiss(); accept() }) { Text("确认") } },
        dismissButton = { TextButton(onClick = dismiss) { Text("取消") } })
}

