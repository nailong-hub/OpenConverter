# v1 keeps minify off; rules deferred to a future release build pass.

# UniFFI + JNA runtime bindings (required when R8 minify is enabled).
-keep class com.sun.jna.** { *; }
-keep interface com.sun.jna.** { *; }
-dontwarn com.sun.jna.**
-keep class uniffi.openconverter_uniffi.** { *; }
