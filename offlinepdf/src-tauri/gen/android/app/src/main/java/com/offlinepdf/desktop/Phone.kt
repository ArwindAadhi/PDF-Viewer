package com.offlinepdf.desktop

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentAdapter
import android.print.PrintDocumentInfo
import android.print.PrintManager
import android.provider.OpenableColumns
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import androidx.core.content.FileProvider
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.io.IOException
import java.io.InputStream
import kotlin.concurrent.thread

@InvokeArg
class PickArgs {
  var multiple: Boolean = false
  var types: Array<String> = arrayOf("application/pdf")
}

@InvokeArg
class FileArgs {
  lateinit var path: String
  lateinit var name: String
  var type: String = "application/pdf"
}

@InvokeArg
class LinkArgs {
  lateinit var url: String
}

/**
 * Files between the phone and the app. The app never works on a file of another app: it gets a copy in its own
 * folder, and results leave it only when the reader saves, shares or prints them.
 */
@TauriPlugin
class Phone(private val activity: Activity) : Plugin(activity) {
  private val folder = File(activity.filesDir, "documents").apply { mkdirs() }
  private val waiting = ArrayDeque<Uri>()

  override fun load(webView: WebView) = take(activity.intent)

  override fun onNewIntent(intent: Intent) = take(intent)

  /** Remembers files that another app asked to open. The interface collects them once it is ready. */
  private fun take(intent: Intent?) {
    // Coming back through the list of recent apps repeats the intent the app was started with.
    if (intent == null || intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
    val uris = when (intent.action) {
      Intent.ACTION_VIEW -> listOfNotNull(intent.data)
      Intent.ACTION_SEND -> listOfNotNull(stream(intent))
      Intent.ACTION_SEND_MULTIPLE -> streams(intent)
      else -> return
    }
    synchronized(waiting) { waiting.addAll(uris) }
    activity.intent = Intent(Intent.ACTION_MAIN)
  }

  @Suppress("DEPRECATION")
  private fun stream(i: Intent): Uri? =
    if (Build.VERSION.SDK_INT >= 33) i.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java) else i.getParcelableExtra(Intent.EXTRA_STREAM)

  @Suppress("DEPRECATION")
  private fun streams(i: Intent): List<Uri> =
    (if (Build.VERSION.SDK_INT >= 33) i.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java) else i.getParcelableArrayListExtra(Intent.EXTRA_STREAM)) ?: emptyList()

  /** Copies files in and answers with their paths. One bad file does not lose the others. */
  private fun bring(invoke: Invoke, uris: List<Uri>) {
    thread {
      val paths = JSArray()
      var problem: String? = null
      for (u in uris) {
        try {
          paths.put(copyIn(u).path)
        } catch (e: Exception) {
          problem = if (e is IOException) "The file could not be copied. The phone may be out of space." else "The other app did not allow reading this file."
        }
      }
      invoke.resolve(JSObject().apply {
        put("paths", paths)
        put("problem", problem ?: "")
      })
    }
  }

  private fun copyIn(uri: Uri): File {
    // Only files that other apps offer: no paths, and nothing from the inside of this app.
    if (uri.scheme != "content" || uri.authority.orEmpty().startsWith(activity.packageName)) throw SecurityException()
    val name = nameOf(uri)
    val part = File.createTempFile("in", null, activity.cacheDir)
    try {
      val input = activity.contentResolver.openInputStream(uri) ?: throw IOException()
      input.use { i -> part.outputStream().use { i.copyTo(it) } }
      // The same file again continues where the reader was, instead of piling up copies.
      val stem = name.substringBeforeLast('.', name)
      val ext = name.substringAfterLast('.', "").let { if (it.isEmpty()) "" else ".$it" }
      var n = 1
      while (true) {
        val to = File(folder, if (n == 1) name else "$stem ($n)$ext")
        if (!to.exists()) {
          if (!part.renameTo(to)) throw IOException()
          return to
        }
        if (same(part, to)) return to
        n++
      }
    } finally {
      part.delete()
    }
  }

  /** The name comes from another app, so it must not lead out of the folder. */
  private fun nameOf(uri: Uri): String {
    val given = activity.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
      if (it.moveToFirst() && !it.isNull(0)) it.getString(0) else null
    } ?: uri.lastPathSegment ?: "Document"
    val clean = given.map { if (it.isISOControl() || it in "/\\:*?\"<>|") '_' else it }.joinToString("").trim().trimStart('.')
    val ext = clean.substringAfterLast('.', "").take(8)
    val stem = clean.substringBeforeLast('.', clean).take(80).ifBlank { "Document" }
    val pdf = activity.contentResolver.getType(uri) == "application/pdf"
    return if (pdf && !ext.equals("pdf", true)) "${if (ext.isEmpty()) stem else "$stem.$ext"}.pdf" else if (ext.isEmpty()) stem else "$stem.$ext"
  }

  private fun same(a: File, b: File): Boolean {
    if (a.length() != b.length()) return false
    a.inputStream().buffered().use { x ->
      b.inputStream().buffered().use { y ->
        val p = ByteArray(65536)
        val q = ByteArray(65536)
        while (true) {
          val n = fill(x, p)
          if (n != fill(y, q)) return false
          if (n == 0) return true
          for (i in 0 until n) if (p[i] != q[i]) return false
        }
      }
    }
  }

  private fun fill(s: InputStream, b: ByteArray): Int {
    var n = 0
    while (n < b.size) {
      val k = s.read(b, n, b.size - n)
      if (k < 0) break
      n += k
    }
    return n
  }

  /** Only documents of the app and its temporary files may leave it, never its database. */
  private fun own(path: String): File {
    val f = File(path).canonicalFile
    if (!f.isFile || listOf(folder, activity.cacheDir).none { f.startsWith(it.canonicalFile) }) throw IOException("This file is not in the app's folder.")
    return f
  }

  @Command
  fun folder(invoke: Invoke) = invoke.resolve(JSObject().apply { put("path", folder.canonicalPath) })

  @Command
  fun incoming(invoke: Invoke) {
    val list = synchronized(waiting) { waiting.toList().also { waiting.clear() } }
    bring(invoke, list)
  }

  @Command
  fun pick(invoke: Invoke) {
    val a = invoke.parseArgs(PickArgs::class.java)
    val i = Intent(Intent.ACTION_OPEN_DOCUMENT)
      .addCategory(Intent.CATEGORY_OPENABLE)
      .setType(if (a.types.size == 1) a.types[0] else "*/*")
      .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, a.multiple)
    if (a.types.size > 1) i.putExtra(Intent.EXTRA_MIME_TYPES, a.types)
    launch(invoke, i, "picked")
  }

  @ActivityCallback
  fun picked(invoke: Invoke, result: ActivityResult) {
    val data = result.data
    val clip = data?.clipData
    val uris = when {
      result.resultCode != Activity.RESULT_OK || data == null -> emptyList()
      clip != null -> (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri }
      else -> listOfNotNull(data.data)
    }
    bring(invoke, uris)
  }

  /** "Save to phone": the reader chooses the place in the system's own window. */
  @Command
  fun export(invoke: Invoke) {
    val a = invoke.parseArgs(FileArgs::class.java)
    val i = Intent(Intent.ACTION_CREATE_DOCUMENT)
      .addCategory(Intent.CATEGORY_OPENABLE)
      .setType(a.type)
      .putExtra(Intent.EXTRA_TITLE, a.name)
    launch(invoke, i, "exported")
  }

  @ActivityCallback
  fun exported(invoke: Invoke, result: ActivityResult) {
    val uri = result.data?.data
    if (result.resultCode != Activity.RESULT_OK || uri == null) return invoke.resolve(JSObject().apply { put("saved", false) })
    thread {
      try {
        val f = own(invoke.parseArgs(FileArgs::class.java).path)
        val out = activity.contentResolver.openOutputStream(uri, "wt") ?: throw IOException("The chosen place cannot be written to.")
        out.use { o -> f.inputStream().use { it.copyTo(o) } }
        invoke.resolve(JSObject().apply { put("saved", true) })
      } catch (e: Exception) {
        invoke.reject("The file could not be written there. ${e.message ?: ""}".trim())
      }
    }
  }

  @Command
  fun share(invoke: Invoke) {
    try {
      val a = invoke.parseArgs(FileArgs::class.java)
      val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", own(a.path), a.name)
      val i = Intent(Intent.ACTION_SEND)
        .setType(a.type)
        .putExtra(Intent.EXTRA_STREAM, uri)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      i.clipData = ClipData.newRawUri(a.name, uri)
      activity.startActivity(Intent.createChooser(i, a.name))
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject("The file could not be shared. ${e.message ?: ""}".trim())
    }
  }

  @Command
  fun print(invoke: Invoke) {
    try {
      val a = invoke.parseArgs(FileArgs::class.java)
      // The file is deleted after printing, so it must be a temporary one.
      val f = own(a.path)
      if (!f.startsWith(activity.cacheDir.canonicalFile)) throw IOException("Not a copy for printing.")
      val manager = activity.getSystemService(Context.PRINT_SERVICE) as PrintManager
      manager.print(a.name, Pages(f, a.name), PrintAttributes.Builder().build())
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject("Printing could not start. ${e.message ?: ""}".trim())
    }
  }

  @Command
  fun home(invoke: Invoke) {
    activity.moveTaskToBack(true)
    invoke.resolve()
  }

  @Command
  fun link(invoke: Invoke) {
    val uri = Uri.parse(invoke.parseArgs(LinkArgs::class.java).url)
    if (uri.scheme?.lowercase() !in listOf("http", "https", "mailto")) return invoke.reject("Only web and e-mail links can be opened.")
    try {
      activity.startActivity(Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE))
      invoke.resolve()
    } catch (e: ActivityNotFoundException) {
      invoke.reject("No app on this phone opens this link.")
    }
  }

  private fun launch(invoke: Invoke, i: Intent, back: String) {
    try {
      startActivityForResult(invoke, i, back)
    } catch (e: ActivityNotFoundException) {
      invoke.reject("This phone has no file picker.")
    }
  }
}

/** Hands a finished PDF to the printing service of Android, which offers printers, copies and page ranges. */
private class Pages(private val file: File, private val name: String) : PrintDocumentAdapter() {
  override fun onLayout(old: PrintAttributes?, new: PrintAttributes, cancel: CancellationSignal, back: LayoutResultCallback, extras: Bundle?) {
    if (cancel.isCanceled) return back.onLayoutCancelled()
    val info = PrintDocumentInfo.Builder(name)
      .setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT)
      .setPageCount(PrintDocumentInfo.PAGE_COUNT_UNKNOWN)
      .build()
    back.onLayoutFinished(info, old != new)
  }

  override fun onWrite(pages: Array<out PageRange>, to: ParcelFileDescriptor, cancel: CancellationSignal, back: WriteResultCallback) {
    thread {
      try {
        ParcelFileDescriptor.AutoCloseOutputStream(to).use { o -> file.inputStream().use { it.copyTo(o) } }
        if (cancel.isCanceled) back.onWriteCancelled() else back.onWriteFinished(arrayOf(PageRange.ALL_PAGES))
      } catch (e: IOException) {
        back.onWriteFailed(e.message)
      }
    }
  }

  override fun onFinish() {
    file.delete()
  }
}
