# Models

They run on the computer, inside the engine (`rust/engine/src/vision`, and `watch/sound.rs` for
sounds), with the `rten` library. Nothing is sent anywhere. All are models by Google (MediaPipe,
YAMNet) under the Apache License 2.0.

## The person and the face

- `person.onnx`: finds the person, for blur, new backgrounds and green screen. Input: 256 × 256. Taken from huggingface.co/onnx-community/mediapipe_selfie_segmentation.
- `person_wide.onnx`: finds the same, for wide pictures. Input: 256 × 144. Taken from huggingface.co/onnx-community/mediapipe_selfie_segmentation_landscape.
- `face.onnx`: finds where faces are. Input: 128 × 128. Taken from `face_landmarker.task` from storage.googleapis.com/mediapipe-models.
- `face_points.onnx`: finds 478 points of a face. Input: 256 × 256. Taken from the same file.
- `face_moves.onnx`: finds 52 movements, like blink or smile. Input: 146 points. Taken from the same file.

## Hands and body

- `palm.onnx`: finds where hands are. Input: 192 × 192. Taken from huggingface.co/opencv/palm_detection_mediapipe.
- `hand_points.onnx`: finds 21 points of a hand. Input: 224 × 224. Taken from huggingface.co/opencv/handpose_estimation_mediapipe.
- `body_points.onnx`: finds 33 points of a body. Input: 256 × 256. Taken from huggingface.co/opencv/pose_estimation_mediapipe.

## Sounds

- `sounds.onnx`: finds 521 sounds, like a bark, crying or an alarm. Input: 15600 samples of 16 kHz. Taken from huggingface.co/litert-community/MediaPipe-AudioClassifier-YAMNet.

The three from `face_landmarker.task` and `sounds.onnx` were turned from TFLite into ONNX with `tf2onnx`; the numbers
in them are unchanged; those of `sounds.onnx` are kept as 8-bit numbers, as in the original. When a file is missing, the engine says so once and leaves that effect out.
