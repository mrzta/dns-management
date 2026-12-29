//! What the Android app calls: tools.opsdesk.ns.Core.
use jni::EnvUnowned;
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JByteArray, JClass};
use jni::sys::jlong;

/// UTF-8 bytes both ways, because Java's own strings for native code encode some characters differently.
#[unsafe(no_mangle)]
pub extern "system" fn Java_tools_opsdesk_ns_Core_call<'local>(mut env: EnvUnowned<'local>, _: JClass<'local>, session: jlong, input: JByteArray<'local>) -> JByteArray<'local> {
    env.with_env(|env| -> Result<_, jni::errors::Error> {
        let input = env.convert_byte_array(&input)?;
        env.byte_array_from_slice(crate::ffi::call(session.cast_unsigned(), &input).as_bytes())
    }).resolve::<ThrowRuntimeExAndDefault>()
}
