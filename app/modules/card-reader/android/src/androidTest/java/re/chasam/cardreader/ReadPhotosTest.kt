package re.chasam.cardreader

import android.net.Uri
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Not a check but a measure: reads every photo of a folder of the device and logs the lines. See app/README.md. */
@RunWith(AndroidJUnit4::class)
class ReadPhotosTest {
  @Test
  fun readPhotos() {
    val photos = File("/data/local/tmp/cards").listFiles().orEmpty().sorted()
    assertTrue("no photo in /data/local/tmp/cards", photos.isNotEmpty())
    val context = InstrumentationRegistry.getInstrumentation().targetContext
    for (photo in photos) {
      val done = CountDownLatch(1)
      val answer = JSONObject().put("photo", photo.name)
      val start = System.currentTimeMillis()
      CardReader.read(
        context,
        Uri.fromFile(photo),
        onRead = { lines ->
          answer.put("lines", JSONArray(lines.map { JSONObject().put("text", it.text).put("top", it.top) }))
          done.countDown()
        },
        onError = { answer.put("error", it.message); done.countDown() },
      )
      done.await(30, TimeUnit.SECONDS)
      answer.put("ms", System.currentTimeMillis() - start)
      // The log cuts long lines.
      for (part in answer.toString().chunked(1000)) Log.i("CardReader", part)
      Log.i("CardReader", "END")
    }
  }
}
