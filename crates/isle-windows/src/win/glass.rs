// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The glass's blur in the island's shape: Windows' host backdrop (the desktop behind the window, blurred by
//! Windows) cut out by the island's own outline. The compositor masks a backdrop only through an effect (a mask
//! brush takes no backdrop as its source), so this is Direct2D's alpha mask effect described for the compositor:
//! its first source the backdrop, its second the outline, whose alpha it keeps. Under it the backdrop's colour is
//! lifted a little first (Direct2D's saturation), as GNOME's glass keeps it vivid (theme.js's `saturation`).

use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{
    IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl,
};
use windows::UI::Composition::{
    CompositionBrush, CompositionEffectSourceParameter, CompositionSurfaceBrush, Compositor,
};
use windows::Win32::Foundation::{E_BOUNDS, E_INVALIDARG};
use windows::Win32::Graphics::Direct2D::{CLSID_D2D1AlphaMask, CLSID_D2D1Saturation};
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    GRAPHICS_EFFECT_PROPERTY_MAPPING, IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl,
};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, Result, implement};

/// The effect's two sources, by name.
const BACKDROP: &str = "backdrop";
const OUTLINE: &str = "outline";

/// Direct2D's alpha mask, as the compositor reads an effect: an id, no properties, two sources.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct AlphaMask {
    sources: [IGraphicsEffectSource; 2],
}

// The compositor reads an effect once, on the thread that builds the factory; its sources are composition's own
// effect parameters, which any thread may hold.
unsafe impl Send for AlphaMask {}
unsafe impl Sync for AlphaMask {}

impl IGraphicsEffect_Impl for AlphaMask_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::new())
    }

    fn SetName(&self, _name: &HSTRING) -> Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectSource_Impl for AlphaMask_Impl {}

impl IGraphicsEffectD2D1Interop_Impl for AlphaMask_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(CLSID_D2D1AlphaMask)
    }

    fn GetNamedPropertyMapping(
        &self,
        _name: &PCWSTR,
        _index: *mut u32,
        _mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> Result<()> {
        Err(E_INVALIDARG.into())
    }

    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(0)
    }

    fn GetProperty(&self, _index: u32) -> Result<IPropertyValue> {
        Err(E_BOUNDS.into())
    }

    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        self.sources
            .get(index as usize)
            .cloned()
            .ok_or_else(|| E_BOUNDS.into())
    }

    fn GetSourceCount(&self) -> Result<u32> {
        Ok(self.sources.len() as u32)
    }
}

/// How much more colour the glass keeps of what is behind it (GNOME's clear glass: 0.95 closed, 1.15 open).
const SATURATION: f32 = 1.1;

/// Direct2D's saturation, as the compositor reads an effect: an id, one property (how much), one source.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Saturation {
    source: IGraphicsEffectSource,
    amount: f32,
}

// As AlphaMask.
unsafe impl Send for Saturation {}
unsafe impl Sync for Saturation {}

impl IGraphicsEffect_Impl for Saturation_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::new())
    }

    fn SetName(&self, _name: &HSTRING) -> Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectSource_Impl for Saturation_Impl {}

impl IGraphicsEffectD2D1Interop_Impl for Saturation_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(CLSID_D2D1Saturation)
    }

    fn GetNamedPropertyMapping(
        &self,
        _name: &PCWSTR,
        _index: *mut u32,
        _mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> Result<()> {
        Err(E_INVALIDARG.into())
    }

    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(1)
    }

    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        if index != 0 {
            return Err(E_BOUNDS.into());
        }
        PropertyValue::CreateSingle(self.amount)?.cast()
    }

    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        if index == 0 {
            Ok(self.source.clone())
        } else {
            Err(E_BOUNDS.into())
        }
    }

    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
}

/// The blurred backdrop cut to `outline`'s alpha, its colour lifted; without the lift where the compositor won't
/// take it; an error where it can't at all (no blur to give: the glass is then its tinted solid).
pub fn brush(
    compositor: &Compositor,
    outline: &CompositionSurfaceBrush,
) -> Result<CompositionBrush> {
    let source = |name: &str| -> Result<IGraphicsEffectSource> {
        CompositionEffectSourceParameter::Create(&HSTRING::from(name))?.cast()
    };
    let saturated: IGraphicsEffect = Saturation {
        source: source(BACKDROP)?,
        amount: SATURATION,
    }
    .into();
    let vivid: IGraphicsEffect = AlphaMask {
        sources: [saturated.cast()?, source(OUTLINE)?],
    }
    .into();
    let plain: IGraphicsEffect = AlphaMask {
        sources: [source(BACKDROP)?, source(OUTLINE)?],
    }
    .into();
    let factory = compositor
        .CreateEffectFactory(&vivid)
        .or_else(|_| compositor.CreateEffectFactory(&plain))?;
    let brush = factory.CreateBrush()?;
    brush.SetSourceParameter(
        &HSTRING::from(BACKDROP),
        &compositor.CreateHostBackdropBrush()?,
    )?;
    brush.SetSourceParameter(&HSTRING::from(OUTLINE), outline)?;
    brush.cast()
}
