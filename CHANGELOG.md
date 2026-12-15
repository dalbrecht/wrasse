# Changelog

## 1.0.0 (2026-12-15)


### Features

* **apple:** add the capture form's model and consent ([#37](https://github.com/dalbrecht/wrasse/issues/37)) ([50990c0](https://github.com/dalbrecht/wrasse/commit/50990c032f67d9798db9d3933c2460bb0ba11c41))
* **apple:** add the capture form's SwiftUI screens ([#39](https://github.com/dalbrecht/wrasse/issues/39)) ([92ae698](https://github.com/dalbrecht/wrasse/commit/92ae698c4390560f7730314256d042cfadc1ccc7))
* **apple:** add the WrasseKit package ([#36](https://github.com/dalbrecht/wrasse/issues/36)) ([06ec199](https://github.com/dalbrecht/wrasse/commit/06ec19979c6411b0eb42d978a05e014964c58595))
* **apple:** mark up the screenshot with PencilKit ([#40](https://github.com/dalbrecht/wrasse/issues/40)) ([5199e7b](https://github.com/dalbrecht/wrasse/commit/5199e7b5584634deeaf4fb9012daaceb9274f46e))
* **build:** package the XCFramework and Android AAR ([#20](https://github.com/dalbrecht/wrasse/issues/20)) ([7d0af7e](https://github.com/dalbrecht/wrasse/commit/7d0af7e3a8b1ed89fb3e112529353cc00a43d38c))
* **cli:** load wrasse-cli.toml and call the admin API ([#43](https://github.com/dalbrecht/wrasse/issues/43)) ([b14ce9c](https://github.com/dalbrecht/wrasse/commit/b14ce9cf8c0efa5febd606bde0df9f0c0a1acc7f))
* **core:** add drafts and the recorder ([#14](https://github.com/dalbrecht/wrasse/issues/14)) ([621a7d7](https://github.com/dalbrecht/wrasse/commit/621a7d7e361d3a9d6649011eb10b3768713ecb0f))
* **core:** add schema 1 report types and limits ([#10](https://github.com/dalbrecht/wrasse/issues/10)) ([7d1298f](https://github.com/dalbrecht/wrasse/commit/7d1298f553808b1d23ef9c88ca7d6c0ec3dda2ec))
* **core:** add the log and breadcrumb buffers ([#12](https://github.com/dalbrecht/wrasse/issues/12)) ([31dfd27](https://github.com/dalbrecht/wrasse/commit/31dfd27023aaa0bde76a482f309f63c7ce144f8e))
* **core:** add the redaction engine ([#11](https://github.com/dalbrecht/wrasse/issues/11)) ([65211e7](https://github.com/dalbrecht/wrasse/commit/65211e780e26fc4d0544dee2953e78b3564e3a71))
* **core:** add the upload queue policy ([#15](https://github.com/dalbrecht/wrasse/issues/15)) ([9f41870](https://github.com/dalbrecht/wrasse/commit/9f418705b1f54564c37b53a53375cfbbdce40185))
* **core:** parse and validate WrasseConfig ([#13](https://github.com/dalbrecht/wrasse/issues/13)) ([50e197a](https://github.com/dalbrecht/wrasse/commit/50e197ab00037bfb05efdb325c398c42b19da957))
* **examples:** add the Away Team iOS example app ([#42](https://github.com/dalbrecht/wrasse/issues/42)) ([02e0917](https://github.com/dalbrecht/wrasse/commit/02e0917ac922033aa27fa192aee7dce5fb96f669))
* **ffi:** export the Wrasse facade through UniFFI ([#19](https://github.com/dalbrecht/wrasse/issues/19)) ([fe7408a](https://github.com/dalbrecht/wrasse/commit/fe7408aec37517fcdc87752acfbb0bd12b775e96))
* **runtime:** add the file queue store and HTTP transport ([#17](https://github.com/dalbrecht/wrasse/issues/17)) ([d8cea3f](https://github.com/dalbrecht/wrasse/commit/d8cea3fcc575fc43d0f2ec65aca5d68bf4ae9ca3))
* **server:** add admin report routes and pruning ([#28](https://github.com/dalbrecht/wrasse/issues/28)) ([13ef586](https://github.com/dalbrecht/wrasse/commit/13ef58657902e04b61f9945f021ef79474945699))
* **server:** add colonies, testers and expiries ([#29](https://github.com/dalbrecht/wrasse/issues/29)) ([014d8e8](https://github.com/dalbrecht/wrasse/commit/014d8e879989c5905bd51a86752d85c935a93eb6))
* **server:** add ports, errors and status machine ([#26](https://github.com/dalbrecht/wrasse/issues/26)) ([39b400d](https://github.com/dalbrecht/wrasse/commit/39b400d55c9a5ec98560b811de1751eecca954eb))
* **server:** add report intake handlers ([#27](https://github.com/dalbrecht/wrasse/issues/27)) ([df0f0f9](https://github.com/dalbrecht/wrasse/commit/df0f0f9eea40edbf97c7a1a54d0914a2ef26e05e))
* **server:** add the initial D1 and SQLite schema ([#25](https://github.com/dalbrecht/wrasse/issues/25)) ([cab5f83](https://github.com/dalbrecht/wrasse/commit/cab5f835822f5285eb19af9264f74c15389ba92d))
* **server:** add the SQL MetaStore for D1 and SQLite ([#31](https://github.com/dalbrecht/wrasse/issues/31)) ([1df29c7](https://github.com/dalbrecht/wrasse/commit/1df29c733882047533fa058455e7692451304b94))
* **server:** add the store contract suite ([#30](https://github.com/dalbrecht/wrasse/issues/30)) ([b668586](https://github.com/dalbrecht/wrasse/commit/b6685868fddff72dd3e07fbbc377a2e514d1f20b))
* **web:** load the Wrasse core as WebAssembly ([#23](https://github.com/dalbrecht/wrasse/issues/23)) ([885ee22](https://github.com/dalbrecht/wrasse/commit/885ee220a05dca2eee24a3859f12368fc8ee6767))
* **worker:** add the D1 and R2 adapters ([#32](https://github.com/dalbrecht/wrasse/issues/32)) ([e721aaa](https://github.com/dalbrecht/wrasse/commit/e721aaa15b4cc348d61536c5ef790256d896b0ec))
* **worker:** serve the API, auth and expiry Cron ([#33](https://github.com/dalbrecht/wrasse/issues/33)) ([25032e3](https://github.com/dalbrecht/wrasse/commit/25032e388480265cae5bf7897bce10c53c6bb50a))


### Bug Fixes

* **ci:** reduce Actions artifact storage ([#50](https://github.com/dalbrecht/wrasse/issues/50)) ([31640ca](https://github.com/dalbrecht/wrasse/commit/31640ca0f788d9ba156dac3fa46a8f29c57fd832))
* **worker:** keep the example route at the top level ([87d5c2e](https://github.com/dalbrecht/wrasse/commit/87d5c2eeaf914d70db933590111b5e7e341b042a))
