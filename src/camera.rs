//! Android camera: streams frames from the back camera through the NDK Camera2
//! API into the scan screen, and decodes codes on a worker thread.

use std::{
    ffi::{CStr, c_int, c_void},
    ptr::null_mut,
    sync::{
        Condvar, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

use jni::{JavaVM, objects::JObject};
use ndk_sys as sys;
use slint::{Color, Image, Rgb8Pixel, SharedPixelBuffer, Weak};

use crate::{
    AppWindow,
    scan::{self, Frame, Rotation},
};

#[link(name = "camera2ndk")]
unsafe extern "C" {}

const FRAME_WIDTH: i32 = 1280;
const FRAME_HEIGHT: i32 = 720;
/// The viewfinder keeps every second pixel: plenty for a preview, cheap to convert.
const PREVIEW_STEP: usize = 2;

static ANDROID_APP: OnceLock<slint::android::AndroidApp> = OnceLock::new();
/// Bumped on every start and stop, so stale threads notice they should quit.
static GENERATION: AtomicU64 = AtomicU64::new(0);
static SCANNING: AtomicBool = AtomicBool::new(false);
static LATEST_FRAME: Mutex<Option<Frame>> = Mutex::new(None);
static FRAME_READY: Condvar = Condvar::new();
static LATEST_PREVIEW: Mutex<Option<SharedPixelBuffer<Rgb8Pixel>>> = Mutex::new(None);
static SESSION: Mutex<Option<Session>> = Mutex::new(None);

pub fn init(app: slint::android::AndroidApp) {
    let _ = ANDROID_APP.set(app);
}

/// Opens the camera (asking for permission first if needed) and starts looking for a code.
pub fn start(window: Weak<AppWindow>) {
    SCANNING.store(true, Ordering::SeqCst);
    if SESSION.lock().unwrap().is_some() {
        return;
    }
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;

    thread::spawn(move || {
        log("starting camera");
        let mut asked = false;
        while GENERATION.load(Ordering::SeqCst) == generation {
            match Session::open() {
                Ok(session) => {
                    log("camera open");
                    let rotation = session.rotation;
                    *SESSION.lock().unwrap() = Some(session);
                    set_status(&window, "");
                    process_frames(window, generation, rotation);
                    return;
                }
                // The camera itself is the reliable judge of the permission, so ask
                // once and keep trying until the user answers.
                Err(OpenError::PermissionDenied) => {
                    if !asked {
                        asked = true;
                        log("asking for camera permission");
                        set_status(&window, "Allow camera access to scan your card.");
                        request_permission();
                    }
                    thread::sleep(Duration::from_millis(400));
                }
                Err(OpenError::Failed(message)) => {
                    log(message);
                    set_status(&window, message);
                    return;
                }
            }
        }
    });
}

pub fn stop() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    SCANNING.store(false, Ordering::SeqCst);
    FRAME_READY.notify_all();
    SESSION.lock().unwrap().take();
    LATEST_FRAME.lock().unwrap().take();
    LATEST_PREVIEW.lock().unwrap().take();
}

/// The main color of the card in the current viewfinder frame.
pub fn capture_color() -> Option<Color> {
    LATEST_PREVIEW
        .lock()
        .unwrap()
        .as_ref()
        .map(scan::card_color)
}

fn set_status(window: &Weak<AppWindow>, status: &'static str) {
    let _ = window.upgrade_in_event_loop(move |window| window.set_camera_status(status.into()));
}

/// Worker loop: turns each new frame into a viewfinder image and looks for codes in it.
fn process_frames(window: Weak<AppWindow>, generation: u64, rotation: Rotation) {
    loop {
        let frame = {
            let mut latest = LATEST_FRAME.lock().unwrap();
            while latest.is_none() && GENERATION.load(Ordering::SeqCst) == generation {
                latest = FRAME_READY
                    .wait_timeout(latest, Duration::from_millis(500))
                    .unwrap()
                    .0;
            }
            if GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            latest.take().unwrap()
        };

        let preview = frame.upright_preview(rotation, PREVIEW_STEP);
        *LATEST_PREVIEW.lock().unwrap() = Some(preview.clone());
        let _ = window.upgrade_in_event_loop(move |window| {
            window.set_camera_frame(Image::from_rgb8(preview));
        });

        if SCANNING.load(Ordering::SeqCst) {
            let (luma, width, height) = frame.upright_luma(rotation);
            if let Some((format, value)) = scan::decode(&luma, width, height) {
                if SCANNING.swap(false, Ordering::SeqCst)
                    && GENERATION.load(Ordering::SeqCst) == generation
                {
                    let _ = window.upgrade_in_event_loop(move |window| {
                        window.invoke_code_scanned(value.into(), format);
                    });
                }
            }
        }
    }
}

fn with_activity<T>(
    f: impl FnOnce(&mut jni::JNIEnv, &JObject) -> jni::errors::Result<T>,
) -> Option<T> {
    let Some(app) = ANDROID_APP.get() else {
        log("Android app handle is missing");
        return None;
    };
    let vm = match unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) } {
        Ok(vm) => vm,
        Err(error) => {
            log(&format!("No Java VM: {error}"));
            return None;
        }
    };
    let mut env = match vm.attach_current_thread() {
        Ok(env) => env,
        Err(error) => {
            log(&format!("Could not attach to the Java VM: {error}"));
            return None;
        }
    };
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let result = f(&mut env, &activity);
    if let Err(error) = &result {
        log(&format!("JNI call failed: {error}"));
    }
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    result.ok()
}

fn request_permission() {
    with_activity(|env, activity| {
        let permission = env.new_string("android.permission.CAMERA")?;
        let permissions = env.new_object_array(1, "java/lang/String", &permission)?;
        env.call_method(
            activity,
            "requestPermissions",
            "([Ljava/lang/String;I)V",
            &[(&permissions).into(), 1.into()],
        )?;
        Ok(())
    });
}

enum OpenError {
    PermissionDenied,
    Failed(&'static str),
}

/// Every NDK object of an open camera, released in reverse order on drop.
struct Session {
    manager: *mut sys::ACameraManager,
    device: *mut sys::ACameraDevice,
    reader: *mut sys::AImageReader,
    output: *mut sys::ACaptureSessionOutput,
    container: *mut sys::ACaptureSessionOutputContainer,
    target: *mut sys::ACameraOutputTarget,
    request: *mut sys::ACaptureRequest,
    capture_session: *mut sys::ACameraCaptureSession,
    rotation: Rotation,
    // The NDK keeps pointers to these, so they live as long as the session.
    _device_callbacks: Box<sys::ACameraDevice_StateCallbacks>,
    _session_callbacks: Box<sys::ACameraCaptureSession_stateCallbacks>,
    _image_listener: Box<sys::AImageReader_ImageListener>,
}

// The NDK camera objects may be used and released from any thread.
unsafe impl Send for Session {}

impl Session {
    fn open() -> Result<Session, OpenError> {
        let session = Session {
            manager: unsafe { sys::ACameraManager_create() },
            device: null_mut(),
            reader: null_mut(),
            output: null_mut(),
            container: null_mut(),
            target: null_mut(),
            request: null_mut(),
            capture_session: null_mut(),
            rotation: Rotation::Quarter,
            _device_callbacks: Box::new(sys::ACameraDevice_StateCallbacks {
                context: null_mut(),
                onDisconnected: Some(on_device_disconnected),
                onError: Some(on_device_error),
            }),
            _session_callbacks: Box::new(sys::ACameraCaptureSession_stateCallbacks {
                context: null_mut(),
                onClosed: None,
                onReady: None,
                onActive: None,
            }),
            _image_listener: Box::new(sys::AImageReader_ImageListener {
                context: null_mut(),
                onImageAvailable: Some(on_image_available),
            }),
        };
        if session.manager.is_null() {
            return Err(OpenError::Failed("The camera is not available."));
        }
        unsafe { session.start() }
    }

    unsafe fn start(mut self) -> Result<Session, OpenError> {
        const FAILED: OpenError = OpenError::Failed("The camera could not be started.");
        let camera_ok = sys::camera_status_t::ACAMERA_OK;
        let media_ok = sys::media_status_t::AMEDIA_OK;

        unsafe {
            let (camera_id, sensor_degrees) =
                back_camera(self.manager).ok_or(OpenError::Failed("No back camera was found."))?;
            self.rotation = Rotation::from_degrees(sensor_degrees);

            let callbacks = &mut *self._device_callbacks as *mut _;
            let status = sys::ACameraManager_openCamera(
                self.manager,
                camera_id.as_ptr(),
                callbacks,
                &mut self.device,
            );
            if status == sys::camera_status_t::ACAMERA_ERROR_PERMISSION_DENIED {
                return Err(OpenError::PermissionDenied);
            } else if status != camera_ok {
                return Err(OpenError::Failed("The camera is in use by another app."));
            }

            if sys::AImageReader_new(
                FRAME_WIDTH,
                FRAME_HEIGHT,
                sys::AIMAGE_FORMATS::AIMAGE_FORMAT_YUV_420_888.0 as i32,
                2,
                &mut self.reader,
            ) != media_ok
            {
                return Err(FAILED);
            }
            let listener = &mut *self._image_listener as *mut _;
            sys::AImageReader_setImageListener(self.reader, listener);
            let mut window = null_mut();
            if sys::AImageReader_getWindow(self.reader, &mut window) != media_ok {
                return Err(FAILED);
            }

            if sys::ACaptureSessionOutputContainer_create(&mut self.container) != camera_ok
                || sys::ACaptureSessionOutput_create(window, &mut self.output) != camera_ok
                || sys::ACaptureSessionOutputContainer_add(self.container, self.output) != camera_ok
                || sys::ACameraOutputTarget_create(window, &mut self.target) != camera_ok
                || sys::ACameraDevice_createCaptureRequest(
                    self.device,
                    sys::ACameraDevice_request_template::TEMPLATE_PREVIEW,
                    &mut self.request,
                ) != camera_ok
                || sys::ACaptureRequest_addTarget(self.request, self.target) != camera_ok
            {
                return Err(FAILED);
            }

            let autofocus = sys::acamera_metadata_enum_acamera_control_af_mode::ACAMERA_CONTROL_AF_MODE_CONTINUOUS_PICTURE.0 as u8;
            sys::ACaptureRequest_setEntry_u8(
                self.request,
                sys::acamera_metadata_tag::ACAMERA_CONTROL_AF_MODE.0,
                1,
                &autofocus,
            );

            if sys::ACameraDevice_createCaptureSession(
                self.device,
                self.container,
                &*self._session_callbacks,
                &mut self.capture_session,
            ) != camera_ok
            {
                return Err(FAILED);
            }
            let mut request = self.request;
            if sys::ACameraCaptureSession_setRepeatingRequest(
                self.capture_session,
                null_mut(),
                1,
                &mut request,
                null_mut(),
            ) != camera_ok
            {
                return Err(FAILED);
            }
        }
        Ok(self)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            if !self.capture_session.is_null() {
                sys::ACameraCaptureSession_stopRepeating(self.capture_session);
                sys::ACameraCaptureSession_close(self.capture_session);
            }
            if !self.request.is_null() {
                sys::ACaptureRequest_free(self.request);
            }
            if !self.target.is_null() {
                sys::ACameraOutputTarget_free(self.target);
            }
            if !self.container.is_null() {
                sys::ACaptureSessionOutputContainer_free(self.container);
            }
            if !self.output.is_null() {
                sys::ACaptureSessionOutput_free(self.output);
            }
            if !self.device.is_null() {
                sys::ACameraDevice_close(self.device);
            }
            if !self.reader.is_null() {
                sys::AImageReader_delete(self.reader);
            }
            if !self.manager.is_null() {
                sys::ACameraManager_delete(self.manager);
            }
        }
    }
}

/// Finds the first back-facing camera and its sensor orientation in degrees.
unsafe fn back_camera(manager: *mut sys::ACameraManager) -> Option<(Box<CStr>, i32)> {
    unsafe {
        let mut ids = null_mut();
        if sys::ACameraManager_getCameraIdList(manager, &mut ids)
            != sys::camera_status_t::ACAMERA_OK
            || ids.is_null()
        {
            return None;
        }
        let count = (*ids).numCameras.max(0) as usize;
        let mut found = None;
        for index in 0..count {
            let id = *(*ids).cameraIds.add(index);
            let mut metadata = null_mut();
            if sys::ACameraManager_getCameraCharacteristics(manager, id, &mut metadata)
                != sys::camera_status_t::ACAMERA_OK
            {
                continue;
            }
            let facing = metadata_u8(metadata, sys::acamera_metadata_tag::ACAMERA_LENS_FACING.0);
            let orientation = metadata_i32(
                metadata,
                sys::acamera_metadata_tag::ACAMERA_SENSOR_ORIENTATION.0,
            );
            sys::ACameraMetadata_free(metadata);
            let back =
                sys::acamera_metadata_enum_acamera_lens_facing::ACAMERA_LENS_FACING_BACK.0 as u8;
            if facing == Some(back) {
                found = Some((CStr::from_ptr(id).into(), orientation.unwrap_or(90)));
                break;
            }
        }
        sys::ACameraManager_deleteCameraIdList(ids);
        found
    }
}

unsafe fn metadata_entry(
    metadata: *const sys::ACameraMetadata,
    tag: u32,
) -> Option<sys::ACameraMetadata_const_entry> {
    unsafe {
        let mut entry = std::mem::zeroed::<sys::ACameraMetadata_const_entry>();
        (sys::ACameraMetadata_getConstEntry(metadata, tag, &mut entry)
            == sys::camera_status_t::ACAMERA_OK
            && entry.count > 0)
            .then_some(entry)
    }
}

unsafe fn metadata_u8(metadata: *const sys::ACameraMetadata, tag: u32) -> Option<u8> {
    unsafe { metadata_entry(metadata, tag).map(|entry| *entry.data.u8_) }
}

unsafe fn metadata_i32(metadata: *const sys::ACameraMetadata, tag: u32) -> Option<i32> {
    unsafe { metadata_entry(metadata, tag).map(|entry| *entry.data.i32_) }
}

unsafe extern "C" fn on_device_disconnected(_: *mut c_void, _: *mut sys::ACameraDevice) {
    log("camera disconnected");
}

unsafe extern "C" fn on_device_error(_: *mut c_void, _: *mut sys::ACameraDevice, error: c_int) {
    log(&format!("camera error {error}"));
}

/// Runs on a camera thread: copies the newest frame for the worker loop.
unsafe extern "C" fn on_image_available(_: *mut c_void, reader: *mut sys::AImageReader) {
    unsafe {
        let mut image = null_mut();
        if sys::AImageReader_acquireLatestImage(reader, &mut image)
            != sys::media_status_t::AMEDIA_OK
            || image.is_null()
        {
            return;
        }
        let frame = copy_frame(image);
        sys::AImage_delete(image);
        if let Some(frame) = frame {
            *LATEST_FRAME.lock().unwrap() = Some(frame);
            FRAME_READY.notify_one();
        }
    }
}

unsafe fn copy_frame(image: *const sys::AImage) -> Option<Frame> {
    unsafe {
        let plane = |index: c_int| -> Option<(Vec<u8>, usize, usize)> {
            let (mut data, mut length, mut row_stride, mut pixel_stride) = (null_mut(), 0, 0, 0);
            let ok = sys::media_status_t::AMEDIA_OK;
            if sys::AImage_getPlaneData(image, index, &mut data, &mut length) != ok
                || sys::AImage_getPlaneRowStride(image, index, &mut row_stride) != ok
                || sys::AImage_getPlanePixelStride(image, index, &mut pixel_stride) != ok
                || data.is_null()
            {
                return None;
            }
            let bytes = std::slice::from_raw_parts(data, length.max(0) as usize).to_vec();
            Some((bytes, row_stride as usize, pixel_stride as usize))
        };
        let (mut width, mut height) = (0, 0);
        sys::AImage_getWidth(image, &mut width);
        sys::AImage_getHeight(image, &mut height);
        let (y, y_row_stride, _) = plane(0)?;
        let (u, uv_row_stride, uv_pixel_stride) = plane(1)?;
        let (v, _, _) = plane(2)?;
        let (width, height) = (width as usize, height as usize);
        if y.len() < (height - 1) * y_row_stride + width {
            return None;
        }
        Some(Frame {
            width,
            height,
            y,
            y_row_stride,
            u,
            v,
            uv_row_stride,
            uv_pixel_stride,
        })
    }
}

fn log(message: &str) {
    let Ok(text) = std::ffi::CString::new(message) else {
        return;
    };
    unsafe {
        sys::__android_log_write(
            sys::android_LogPriority::ANDROID_LOG_INFO.0 as c_int,
            c"simple_card".as_ptr(),
            text.as_ptr(),
        );
    }
}
