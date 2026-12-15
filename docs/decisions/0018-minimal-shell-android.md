# ADR 0018: Minimal shell direction + Android spike
Accepted 15 Dec 2026. Jason: less reliant on other languages,
only TangoCode where realistic.
- Shell boundary stays narrow: HTML in, tap:<label> out.
- Android: cargo-apk spike first to prove shell on Android,
  then Gradle if it works. Signing key is Jason's.
- Minimal path: trim/fork wry+tao (MIT), own bridge (done),
  replace tao with platform calls, wry with direct platform
  web-views, long-term own renderer (2D stage).
- End state (ADR 0013): everything in TangoCode except a
  small owned platform-glue layer.
