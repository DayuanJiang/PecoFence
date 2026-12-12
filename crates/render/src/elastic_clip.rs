//! Interop between the shared Direct2D contour and a Composition path clip.
use crate::comp;
use core::ffi::c_void;
use windows_canvas::Path;
use windows_composition::Visual;
use windows_core::{HRESULT, IUnknown, Interface, Result};

use comp::{IGeometrySource2D, IGeometrySource2D_Impl};

#[windows_core::interface("0657af73-53fd-47cf-84ff-c8492d2a80a3")]
unsafe trait IGeometrySource2DInterop: IUnknown {
    fn get_geometry(&self, value: *mut *mut c_void) -> HRESULT;
    fn try_get_geometry_using_factory(
        &self,
        factory: *mut c_void,
        value: *mut *mut c_void,
    ) -> HRESULT;
}

#[windows_core::implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct GeometrySource(Path);

impl IGeometrySource2D_Impl for GeometrySource_Impl {}

impl IGeometrySource2DInterop_Impl for GeometrySource_Impl {
    unsafe fn get_geometry(&self, value: *mut *mut c_void) -> HRESULT {
        // The path's derived Direct2D interface has the base ID2D1Geometry vtable.
        unsafe { value.write(self.0.raw().clone().into_raw()) };
        HRESULT(0)
    }

    unsafe fn try_get_geometry_using_factory(
        &self,
        _: *mut c_void,
        value: *mut *mut c_void,
    ) -> HRESULT {
        // Ask the compositor to import the geometry via GetGeometry.
        unsafe { value.write(core::ptr::null_mut()) };
        HRESULT(0)
    }
}

pub(crate) fn has_clip(visual: &Visual) -> bool {
    visual
        .as_raw()
        .cast::<comp::Visual>()
        .ok()
        .and_then(|v| v.Clip().ok())
        .and_then(|clip| clip.cast::<comp::CompositionGeometricClip>().ok())
        .and_then(|clip| clip.Geometry().ok())
        .is_some_and(|geometry| geometry.cast::<comp::CompositionPathGeometry>().is_ok())
}

pub(crate) fn clip(compositor: &comp::Compositor, visual: &Visual, path: Path) -> Result<()> {
    let geometry_source: IGeometrySource2D = GeometrySource(path).into();
    let path = comp::CompositionPath::Create(&geometry_source)?;
    let visual: comp::Visual = visual.as_raw().cast()?;
    let geometry = visual
        .Clip()
        .ok()
        .and_then(|clip| clip.cast::<comp::CompositionGeometricClip>().ok())
        .and_then(|clip| clip.Geometry().ok())
        .and_then(|geometry| geometry.cast::<comp::CompositionPathGeometry>().ok());
    let geometry = match geometry {
        Some(geometry) => geometry,
        None => {
            let geometry = compositor.CreatePathGeometry()?;
            let clip = compositor.CreateGeometricClipWithGeometry(&geometry)?;
            visual.SetClip(&clip)?;
            geometry
        }
    };
    geometry.SetPath(&path)
}
