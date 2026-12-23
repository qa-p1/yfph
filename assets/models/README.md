# On-Device Models (M5, V4, T1)

Large ML models are downloaded on demand only when the user taps Download inside yfph (never in the
background, never automatically).

- **Selfie segmenter (M5):** MediaPipe `selfie_segmenter_landscape` (256x144 ONNX, Apache 2.0) —
  when absent, yfph uses its built-in zero-download real-time portrait segmenter.
- **Face / hand / pose landmarks (V4):** MediaPipe Landmarker models (Apache 2.0).
- **Speech recognition (T1):** Sherpa-ONNX streaming Zipformer / Whisper tiny models (Apache 2.0 / MIT).
