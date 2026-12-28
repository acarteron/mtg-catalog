package re.chasam.cardreader

import android.content.Context
import android.net.Uri
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.latin.TextRecognizerOptions

/** A line of text and its distance from the top of the photo, in pixels. */
class ReadLine(val text: String, val top: Int)

/** Reads the text of a photo on the device. Knows nothing of Expo, so that the game can use it too. */
object CardReader {
  fun read(context: Context, photo: Uri, onRead: (List<ReadLine>) -> Unit, onError: (Exception) -> Unit) {
    val image = try {
      InputImage.fromFilePath(context, photo)
    } catch (e: Exception) {
      return onError(e)
    }
    val recognizer = TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)
    recognizer.process(image)
      .addOnSuccessListener { text ->
        onRead(text.textBlocks.flatMap { it.lines }.map { ReadLine(it.text, it.boundingBox?.top ?: 0) })
      }
      .addOnFailureListener(onError)
      .addOnCompleteListener { recognizer.close() }
  }
}
