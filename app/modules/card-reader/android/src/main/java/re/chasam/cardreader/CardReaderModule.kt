package re.chasam.cardreader

import android.net.Uri
import expo.modules.kotlin.Promise
import expo.modules.kotlin.exception.CodedException
import expo.modules.kotlin.exception.Exceptions
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

class CardReaderModule : Module() {
  override fun definition() = ModuleDefinition {
    Name("CardReader")

    AsyncFunction("read") { uri: String, promise: Promise ->
      val context = appContext.reactContext ?: throw Exceptions.ReactContextLost()
      CardReader.read(
        context,
        Uri.parse(uri),
        onRead = { lines -> promise.resolve(lines.map { mapOf("text" to it.text, "top" to it.top) }) },
        onError = { promise.reject(CodedException("ERR_CARD_READER", it.message, it)) },
      )
    }
  }
}
