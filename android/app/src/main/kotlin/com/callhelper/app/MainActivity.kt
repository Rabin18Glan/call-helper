package com.callhelper.app

import android.Manifest
import android.app.NativeActivity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.util.Log
import android.view.WindowInsets
import java.io.File
import java.io.FileOutputStream
import kotlin.math.min

/**
 * Minimal NativeActivity host for the Slint Rust UI.
 *
 * Exposes three clean native capabilities to Rust over JNI:
 * 1. One-tap phone calling (`ACTION_CALL` with runtime permission + `ACTION_DIAL` fallback)
 * 2. Permission-free system photo picking (`ACTION_OPEN_DOCUMENT`) with EXIF rotation & square crop
 * 3. Safe-area inset measurement so the UI never overlaps Android status or navigation bars
 */
class MainActivity : NativeActivity() {

    @Volatile
    private var pendingCallNumber: String? = null

    private external fun nativeOnImagePicked(path: String)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        configureSystemBars()
    }

    private fun configureSystemBars() {
        @Suppress("DEPRECATION")
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.insetsController?.setSystemBarsAppearance(
                android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                    android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS,
                android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                    android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            )
        } else {
            window.statusBarColor = 0xFFF8F6F2.toInt()
            window.navigationBarColor = 0xFFF8F6F2.toInt()
        }
    }

    /** Called from Rust over JNI to locate persistent private app storage. */
    fun getDataDirPath(): String = filesDir.absolutePath

    /** Called from Rust over JNI to keep UI clear of the Android status bar / cutout. */
    fun getTopInsetDp(): Float {
        val density = resources.displayMetrics.density.coerceAtLeast(1f)
        val px = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.decorView.rootWindowInsets
                ?.getInsets(WindowInsets.Type.statusBars() or WindowInsets.Type.displayCutout())
                ?.top ?: fallbackStatusBarHeightPx()
        } else {
            fallbackStatusBarHeightPx()
        }
        return (px / density).coerceAtLeast(24f)
    }

    /** Called from Rust over JNI to keep UI clear of gesture / 3-button navigation bars. */
    fun getBottomInsetDp(): Float {
        val density = resources.displayMetrics.density.coerceAtLeast(1f)
        val px = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.decorView.rootWindowInsets
                ?.getInsets(WindowInsets.Type.navigationBars())
                ?.bottom ?: fallbackNavBarHeightPx()
        } else {
            fallbackNavBarHeightPx()
        }
        return (px / density).coerceAtLeast(16f)
    }

    private fun fallbackStatusBarHeightPx(): Int {
        val id = resources.getIdentifier("status_bar_height", "dimen", "android")
        return if (id > 0) resources.getDimensionPixelSize(id) else 0
    }

    private fun fallbackNavBarHeightPx(): Int {
        val id = resources.getIdentifier("navigation_bar_height", "dimen", "android")
        return if (id > 0) resources.getDimensionPixelSize(id) else 0
    }

    /** Called from Rust over JNI when a user taps a contact card. */
    fun placeCall(rawNumber: String) {
        val sanitized = sanitizePhoneNumber(rawNumber)
        if (sanitized.isEmpty()) {
            Log.w(TAG, "Ignoring call request with empty sanitized number")
            return
        }

        runOnUiThread {
            if (checkSelfPermission(Manifest.permission.CALL_PHONE) == PackageManager.PERMISSION_GRANTED) {
                launchTelIntent(Intent.ACTION_CALL, sanitized)
            } else {
                pendingCallNumber = sanitized
                requestPermissions(arrayOf(Manifest.permission.CALL_PHONE), REQ_CALL_PHONE)
            }
        }
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == REQ_CALL_PHONE) {
            val number = pendingCallNumber ?: return
            pendingCallNumber = null

            val granted = grantResults.isNotEmpty() &&
                grantResults[0] == PackageManager.PERMISSION_GRANTED
            val action = if (granted) Intent.ACTION_CALL else Intent.ACTION_DIAL
            launchTelIntent(action, number)
        }
    }

    private fun launchTelIntent(action: String, dialableNumber: String) {
        val intent = Intent(action, Uri.parse("tel:${Uri.encode(dialableNumber)}")).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        try {
            startActivity(intent)
        } catch (err: Exception) {
            Log.e(TAG, "Failed to launch $action for number", err)
            if (action == Intent.ACTION_CALL) {
                try {
                    startActivity(
                        Intent(Intent.ACTION_DIAL, Uri.parse("tel:${Uri.encode(dialableNumber)}"))
                            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    )
                } catch (fallbackErr: Exception) {
                    Log.e(TAG, "Fallback ACTION_DIAL also failed", fallbackErr)
                }
            }
        }
    }

    /** Called from Rust over JNI when choosing a contact photo. */
    fun pickImage() {
        runOnUiThread {
            val openDoc = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                addCategory(Intent.CATEGORY_OPENABLE)
                type = "image/*"
            }
            try {
                @Suppress("DEPRECATION")
                startActivityForResult(openDoc, REQ_PICK_IMAGE)
            } catch (_: ActivityNotFoundException) {
                val fallback = Intent(Intent.ACTION_GET_CONTENT).apply {
                    addCategory(Intent.CATEGORY_OPENABLE)
                    type = "image/*"
                }
                try {
                    @Suppress("DEPRECATION")
                    startActivityForResult(fallback, REQ_PICK_IMAGE)
                } catch (err: Exception) {
                    Log.e(TAG, "No image picker available on device", err)
                    nativeOnImagePicked("")
                }
            }
        }
    }

    @Deprecated("Required for NativeActivity compatibility without AppCompat")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != REQ_PICK_IMAGE) return

        val uri = if (resultCode == RESULT_OK) data?.data else null
        if (uri == null) {
            nativeOnImagePicked("")
            return
        }

        Thread {
            val savedPath = persistPickedImage(uri).orEmpty()
            nativeOnImagePicked(savedPath)
        }.start()
    }

    /**
     * Decodes, EXIF-rotates, center-crops, and saves the picked image into private `photos/`
     * storage so it loads instantaneously and survives gallery deletions or app restarts.
     */
    private fun persistPickedImage(uri: Uri): String? {
        return try {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            contentResolver.openInputStream(uri)?.use { stream ->
                BitmapFactory.decodeStream(stream, null, bounds)
            }
            if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null

            val sampleSize = computeInSampleSize(bounds.outWidth, bounds.outHeight, TARGET_PHOTO_PX)
            val decodeOpts = BitmapFactory.Options().apply { inSampleSize = sampleSize }
            val decoded = contentResolver.openInputStream(uri)?.use { stream ->
                BitmapFactory.decodeStream(stream, null, decodeOpts)
            } ?: return null

            val oriented = applyExifOrientation(uri, decoded)
            val square = centerCropAndScale(oriented, TARGET_PHOTO_PX)
            if (oriented !== decoded) decoded.recycle()
            if (square !== oriented) oriented.recycle()

            val photosDir = File(filesDir, "photos").apply { mkdirs() }
            val dest = File(photosDir, "contact_${System.currentTimeMillis()}.jpg")
            FileOutputStream(dest).use { out ->
                square.compress(Bitmap.CompressFormat.JPEG, 88, out)
            }
            square.recycle()
            dest.absolutePath
        } catch (err: Exception) {
            Log.e(TAG, "Failed to process picked image", err)
            null
        }
    }

    private fun applyExifOrientation(uri: Uri, bitmap: Bitmap): Bitmap {
        val orientation = try {
            contentResolver.openInputStream(uri)?.use { stream ->
                ExifInterface(stream).getAttributeInt(
                    ExifInterface.TAG_ORIENTATION,
                    ExifInterface.ORIENTATION_NORMAL
                )
            } ?: ExifInterface.ORIENTATION_NORMAL
        } catch (_: Exception) {
            ExifInterface.ORIENTATION_NORMAL
        }

        val matrix = Matrix()
        when (orientation) {
            ExifInterface.ORIENTATION_ROTATE_90 -> matrix.postRotate(90f)
            ExifInterface.ORIENTATION_ROTATE_180 -> matrix.postRotate(180f)
            ExifInterface.ORIENTATION_ROTATE_270 -> matrix.postRotate(270f)
            ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> matrix.preScale(-1f, 1f)
            ExifInterface.ORIENTATION_FLIP_VERTICAL -> matrix.preScale(1f, -1f)
            else -> return bitmap
        }
        return Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, matrix, true)
    }

    private fun centerCropAndScale(bitmap: Bitmap, targetPx: Int): Bitmap {
        val side = min(bitmap.width, bitmap.height)
        val x = (bitmap.width - side) / 2
        val y = (bitmap.height - side) / 2
        val cropped = Bitmap.createBitmap(bitmap, x, y, side, side)
        if (side <= targetPx) return cropped
        val scaled = Bitmap.createScaledBitmap(cropped, targetPx, targetPx, true)
        if (scaled !== cropped) cropped.recycle()
        return scaled
    }

    private fun computeInSampleSize(width: Int, height: Int, targetPx: Int): Int {
        var inSampleSize = 1
        while ((width / (inSampleSize * 2)) >= targetPx && (height / (inSampleSize * 2)) >= targetPx) {
            inSampleSize *= 2
        }
        return inSampleSize
    }

    private fun sanitizePhoneNumber(raw: String): String {
        val sb = StringBuilder(raw.length)
        raw.trim().forEachIndexed { idx, ch ->
            if (ch.isDigit() || ch == '*' || ch == '#' || (ch == '+' && idx == 0)) {
                sb.append(ch)
            }
        }
        return sb.toString()
    }

    companion object {
        private const val TAG = "CallHelper"
        private const val REQ_CALL_PHONE = 1001
        private const val REQ_PICK_IMAGE = 1002
        private const val TARGET_PHOTO_PX = 512

        init {
            System.loadLibrary("call_helper")
        }
    }
}
