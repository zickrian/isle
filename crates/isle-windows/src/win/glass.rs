// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{
    IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl,
};
use windows::UI::Composition::{
    CompositionBrush, CompositionEffectSourceParameter, CompositionSurfaceBrush, Compositor,
};
use windows::Win32::Foundation::{E_BOUNDS, E_INVALIDARG};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1AlphaMask, CLSID_D2D1ArithmeticComposite, CLSID_D2D1GammaTransfer, CLSID_D2D1Invert,
    CLSID_D2D1Saturation,
};
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    GRAPHICS_EFFECT_PROPERTY_MAPPING, IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl,
};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, Result, implement};

use crate::look::GATHERED;

/// The effect's two sources, by name.
const BACKDROP: &str = "backdrop";
const OUTLINE: &str = "outline";

/// One of an effect's properties, as Direct2D numbers them.
#[derive(Clone, Copy)]
enum Property {
    Number(f32),
    Numbers([f32; 4]),
    Flag(bool),
}

/// One of Direct2D's effects, as the compositor reads an effect: an id, its properties in order, its sources.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Effect {
    id: GUID,
    properties: Vec<Property>,
    sources: Vec<IGraphicsEffectSource>,
}

// The compositor reads an effect once, on the thread that builds the factory; its sources are composition's own
// effect parameters, which any thread may hold.
unsafe impl Send for Effect {}
unsafe impl Sync for Effect {}

impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::new())
    }

    fn SetName(&self, _name: &HSTRING) -> Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectSource_Impl for Effect_Impl {}

impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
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
        Ok(self.properties.len() as u32)
    }

    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        match self.properties.get(index as usize) {
            Some(Property::Number(number)) => PropertyValue::CreateSingle(*number)?.cast(),
            Some(Property::Numbers(numbers)) => PropertyValue::CreateSingleArray(numbers)?.cast(),
            Some(Property::Flag(flag)) => PropertyValue::CreateBoolean(*flag)?.cast(),
            None => Err(E_BOUNDS.into()),
        }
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

/// How much more colour the glass keeps of what is behind it where its light isn't held (GNOME's clear glass: 0.95
/// closed, 1.15 open).
const SATURATION: f32 = 1.1;

fn effect(
    id: GUID,
    properties: Vec<Property>,
    sources: Vec<IGraphicsEffectSource>,
) -> Result<IGraphicsEffectSource> {
    let effect: IGraphicsEffect = Effect {
        id,
        properties,
        sources,
    }
    .into();
    effect.cast()
}

/// The blurred backdrop cut to `outline`'s alpha, toned as GNOME's glass tones it, and whether it is: its light held
/// down (bright things behind the island more than dark ones: by (1 - `reach`) × light^`curve`, so white words read
/// over a white window), its colour kept round that light, `colour` times as far from it; and where `outline` is white
/// (`paint::glass_mask`) more of its colour, which gathers along the edge as thick glass gathers it. (Windows lets no
/// backdrop be bent: "Backdrop brushes cannot be transformed".) Else the backdrop as it is, where the compositor won't
/// take that; an error where it can't at all (no blur to give).
pub fn brush(
    compositor: &Compositor,
    outline: &CompositionSurfaceBrush,
    [curve, reach, colour]: [f32; 3],
) -> Result<(CompositionBrush, bool)> {
    let source = |name: &str| -> Result<IGraphicsEffectSource> {
        CompositionEffectSourceParameter::Create(&HSTRING::from(name))?.cast()
    };
    let saturated = |amount: f32| {
        effect(
            CLSID_D2D1Saturation,
            vec![Property::Number(amount)],
            vec![source(BACKDROP)?],
        )
    };
    let cut = |from: IGraphicsEffectSource| -> Result<IGraphicsEffect> {
        effect(
            CLSID_D2D1AlphaMask,
            Vec::new(),
            vec![from, source(OUTLINE)?],
        )?
        .cast()
    };
    // `both` × a × b + `first` × a + `second` × b, kept within black and white.
    let sum =
        |a: IGraphicsEffectSource, b: IGraphicsEffectSource, [both, first, second]: [f32; 3]| {
            effect(
                CLSID_D2D1ArithmeticComposite,
                vec![
                    Property::Numbers([both, first, second, 0.0]),
                    Property::Flag(true),
                ],
                vec![a, b],
            )
        };
    let inverted = |from| effect(CLSID_D2D1Invert, Vec::new(), vec![from]);
    // Red, green and blue each to `amplitude` × itself ^ `exponent`; alpha left alone; clamped.
    let transfer = |from: IGraphicsEffectSource, amplitude: f32, exponent: f32| {
        let channel = |amplitude: f32, exponent: f32, alone: bool| {
            [
                Property::Number(amplitude),
                Property::Number(exponent),
                Property::Number(0.0),
                Property::Flag(alone),
            ]
        };
        let bent = channel(amplitude, exponent, false);
        let properties = [bent, bent, bent, channel(1.0, 1.0, true)]
            .concat()
            .into_iter()
            .chain([Property::Flag(true)])
            .collect();
        effect(CLSID_D2D1GammaTransfer, properties, vec![from])
    };
    let held = || -> Result<IGraphicsEffect> {
        // What the light loses, added to the negative: taken off the picture itself, it would take off how solid that
        // is too.
        let lost = transfer(saturated(0.0)?, 1.0 - reach, curve)?;
        let toned = inverted(sum(inverted(saturated(colour)?)?, lost, [0.0, 1.0, 1.0])?)?;
        // Twice as vivid less itself: only its colour.
        let vivid = sum(saturated(2.0)?, source(BACKDROP)?, [0.0, 1.0, -1.0])?;
        let gathered = sum(vivid, source(OUTLINE)?, [1.0, 0.0, 0.0])?;
        cut(sum(toned, gathered, [0.0, 1.0, GATHERED as f32])?)
    };
    let backdrop: CompositionBrush = compositor.CreateHostBackdropBrush()?.cast()?;
    let made = |graph: IGraphicsEffect| -> Result<CompositionBrush> {
        let brush = compositor.CreateEffectFactory(&graph)?.CreateBrush()?;
        brush.SetSourceParameter(&HSTRING::from(BACKDROP), &backdrop)?;
        brush.SetSourceParameter(&HSTRING::from(OUTLINE), outline)?;
        brush.cast()
    };
    if let Ok(brush) = held().and_then(made) {
        return Ok((brush, true));
    }
    let brush = made(cut(saturated(SATURATION)?)?).or_else(|_| made(cut(source(BACKDROP)?)?))?;
    Ok((brush, false))
}
