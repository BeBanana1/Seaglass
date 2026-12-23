# Instantiated by reflection from Rust (register_android_plugin).
-keep class dev.seaglass.mobile.SeaglassPlugin { *; }
-keep class dev.seaglass.mobile.LoginArgs { *; }
# Only called through JNI from Rust (`src/direct.rs`, gitea#169): invisible to R8.
-keep class dev.seaglass.mobile.Bridge { public static *; }
# Created by reflection when ML Kit starts (QR scanner, #178). firebase-components 16.1.0, which
# the scanner pulls in, only keeps the classes: R8 then removes their constructor, ML Kit has none
# of its components and `GmsBarcodeScanning.getClient` throws a NullPointerException.
-keep class * implements com.google.firebase.components.ComponentRegistrar { <init>(); }
