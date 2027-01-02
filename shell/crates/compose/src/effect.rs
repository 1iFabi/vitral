//! Minimal effect graph nodes for `CompositionEffectFactory`: the compositor only needs to be
//! told which Direct2D effect it is and what its properties are.
use windows::core::*;
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl, IGraphicsEffect_Impl};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::Graphics::Direct2D::*;

/// What to call the strength of `Effect::blur` when animating it.
pub const BLUR: &HSTRING = h!("blur.BlurAmount");

pub enum Value {
    F32(f32),
    U32(u32),
    Bool(bool),
}

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
pub struct Effect {
    /// Only what is animated needs one.
    name: &'static str,
    id: GUID,
    values: Vec<Value>,
    source: IGraphicsEffectSource,
}

impl Effect {
    pub fn saturation(source: IGraphicsEffectSource, amount: f32) -> IGraphicsEffect {
        Effect { name: "", id: CLSID_D2D1Saturation, values: vec![Value::F32(amount)], source }.into()
    }
    /// Light is held back much more than what is dark, which even gets a little lighter.
    pub fn hold(source: IGraphicsEffectSource) -> IGraphicsEffect {
        // Amplitude, exponent, offset and whether it is left alone: red, green, blue, and alpha, which is. Then whether to clamp.
        let channel = |alpha: bool| [Value::F32(if alpha { 1.0 } else { 0.43 }), Value::F32(if alpha { 1.0 } else { 0.5 }), Value::F32(0.0), Value::Bool(alpha)];
        let values = [false, false, false, true].into_iter().flat_map(channel).chain([Value::Bool(true)]).collect();
        Effect { name: "", id: CLSID_D2D1GammaTransfer, values, source }.into()
    }
    pub fn blur(source: IGraphicsEffectSource, sigma: f32) -> IGraphicsEffect {
        // Deviation, optimisation (balanced), border (hard: no transparent edge creeping in).
        Effect { name: "blur", id: CLSID_D2D1GaussianBlur, values: vec![Value::F32(sigma), Value::U32(1), Value::U32(1)], source }.into()
    }
}

impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(self.name.into())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}
impl IGraphicsEffectSource_Impl for Effect_Impl {}
impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }
    fn GetNamedPropertyMapping(&self, name: &PCWSTR, index: *mut u32, how: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        // The first value is the only one that is ever animated.
        if self.name != "blur" || unsafe { name.to_string() }.ok().as_deref() != Some("BlurAmount") {
            return Err(E_INVALIDARG.into());
        }
        unsafe { (*index, *how) = (0, GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT) };
        Ok(())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.values.len() as u32)
    }
    fn GetProperty(&self, i: u32) -> Result<IPropertyValue> {
        match self.values.get(i as usize) {
            Some(Value::F32(v)) => PropertyValue::CreateSingle(*v)?.cast(),
            Some(Value::U32(v)) => PropertyValue::CreateUInt32(*v)?.cast(),
            Some(Value::Bool(v)) => PropertyValue::CreateBoolean(*v)?.cast(),
            None => Err(E_INVALIDARG.into()),
        }
    }
    fn GetSource(&self, _: u32) -> Result<IGraphicsEffectSource> {
        Ok(self.source.clone())
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
}
