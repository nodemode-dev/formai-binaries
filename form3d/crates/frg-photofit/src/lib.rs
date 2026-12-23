//! Photo fitting for form3d faces: MediaPipe's face detector and face landmark models (from the form3d-vision
//! pack) run by our own pure-Rust TensorFlow Lite reader, a pinhole camera, a head pose fit, marker targets for
//! frg-facesolve from the landmarks, and the lip contour from a traced outline. Bytes and values in and out; no
//! I/O.

#![forbid(unsafe_code)]

mod detect;
mod fit;
mod flat;
mod gnm;
mod image;
mod landmark;
mod lips;
mod tflite;

pub use detect::{Detection, Detector};
pub use fit::{fit_face, fit_face_calibrated, fit_pose, marker_moves, marker_points, observed, Calibration, CalibrationUse, Camera, FitOptions, HeadPose, PhotoFit, MARKERS};
pub use gnm::{fit_gnm, gnm_landmarks68, gnm_mediapipe, gnm_mediapipe_markers, GnmFit, GnmFitOptions, GnmLandmark, GnmLandmarkMap, GnmMatches, GnmPoint, GnmView};
pub use image::{Image, Rect};
pub use landmark::{region_from_detection, region_from_points, Landmarker, Landmarks, POINTS};
pub use lips::{lip_contour, lip_fit, lip_moves, LipContour};
pub use tflite::{half, Model};
