# Models

They run on the computer, inside the engine (`rust/engine/src/vision`, and `watch/sound.rs` for
sounds), with the `rten` library. Nothing is sent anywhere. All are models by Google (MediaPipe,
YAMNet) under the Apache License 2.0.

| File | What it finds | Input | Taken from |
| --- | --- | --- | --- |
| `person.onnx` | the person, for blur, new backgrounds and green screen | 256 × 256 | huggingface.co/onnx-community/mediapipe_selfie_segmentation |
| `person_wide.onnx` | the same, for wide pictures | 256 × 144 | huggingface.co/onnx-community/mediapipe_selfie_segmentation_landscape |
| `face.onnx` | where faces are | 128 × 128 | `face_landmarker.task` from storage.googleapis.com/mediapipe-models |
| `face_points.onnx` | 478 points of a face | 256 × 256 | the same file |
| `face_moves.onnx` | 52 movements, like blink or smile | 146 points | the same file |
| `palm.onnx` | where hands are | 192 × 192 | huggingface.co/opencv/palm_detection_mediapipe |
| `hand_points.onnx` | 21 points of a hand | 224 × 224 | huggingface.co/opencv/handpose_estimation_mediapipe |
| `body_points.onnx` | 33 points of a body | 256 × 256 | huggingface.co/opencv/pose_estimation_mediapipe |
| `sounds.onnx` | 521 sounds, like a bark, crying or an alarm | 15600 samples of 16 kHz | huggingface.co/litert-community/MediaPipe-AudioClassifier-YAMNet |

The three from `face_landmarker.task` and `sounds.onnx` were turned from TFLite into ONNX with `tf2onnx`; the numbers
in them are unchanged; those of `sounds.onnx` are kept as 8-bit numbers, as in the original. When a file is missing, the engine says so once and leaves that effect out.
