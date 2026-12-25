use windows::{
    Win32::{
        Graphics::Imaging::*,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
            StructuredStorage::{PROPVARIANT, PropVariantClear, PropVariantToUInt16},
        },
        UI::Shell::SHCreateMemStream,
    },
    core::{Result, w},
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub orientation: u8,
}

pub fn decode(bytes: &[u8], limit: u32) -> Result<Pixels> {
    // All COM objects are released before the worker uninitializes this apartment.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _apartment = Apartment;
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = SHCreateMemStream(Some(bytes)).ok_or_else(|| {
            windows::core::Error::from_hresult(windows::Win32::Foundation::E_OUTOFMEMORY)
        })?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let mut width = 0;
        let mut height = 0;
        frame.GetSize(&mut width, &mut height)?;
        if width == 0
            || height == 0
            || width > 12_000
            || height > 12_000
            || limit == 0
            || limit > 2400
            || u64::from(width) * u64::from(height) > 40_000_000
        {
            return Err(windows::core::Error::from_hresult(
                windows::Win32::Foundation::E_INVALIDARG,
            ));
        }
        let orientation = if let Ok(metadata) = frame.GetMetadataQueryReader() {
            let mut orientation = 1;
            for key in [w!("/app1/ifd/{ushort=274}"), w!("/ifd/{ushort=274}")] {
                let mut value = PROPVARIANT::default();
                if metadata.GetMetadataByName(key, &mut value).is_ok() {
                    orientation = PropVariantToUInt16(&value)
                        .ok()
                        .and_then(|n| u8::try_from(n).ok())
                        .unwrap_or(1);
                    let _ = PropVariantClear(&mut value);
                    break;
                }
                let _ = PropVariantClear(&mut value);
            }
            orientation
        } else {
            1
        };
        let largest = width.max(height);
        let width = if largest > limit {
            (width * limit / largest).max(1)
        } else {
            width
        };
        let height = if largest > limit {
            (height * limit / largest).max(1)
        } else {
            height
        };
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&frame, width, height, WICBitmapInterpolationModeFant)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppRGBA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let stride = width * 4;
        let mut rgba = vec![0; (stride * height) as usize];
        converter.CopyPixels(std::ptr::null(), stride, &mut rgba)?;
        Ok(Pixels {
            width,
            height,
            rgba,
            orientation,
        })
    }
}
