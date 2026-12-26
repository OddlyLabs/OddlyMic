//! JNI boundary uses integer handles, never raw pointers supplied by Java.
mod discovery_check;

use anyhow::{ensure, Result};
use jni::{
    objects::{JClass, JShortArray, JString},
    sys::{jboolean, jint, jlong, jstring},
    JNIEnv,
};
use oddlymic_core::{
    datagram::Transport,
    discovery,
    pairing::{validate_host, Invitation},
    protocol::parse_key,
    sender::{AudioSender, SenderConfig},
    FRAME_SAMPLES,
};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{
        atomic::{AtomicI64, Ordering},
        Mutex, OnceLock,
    },
};

static SENDERS: OnceLock<Mutex<HashMap<i64, AudioSender>>> = OnceLock::new();
static NEXT_HANDLE: AtomicI64 = AtomicI64::new(1);
fn senders() -> &'static Mutex<HashMap<i64, AudioSender>> {
    SENDERS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn report<T: Default>(env: &mut JNIEnv, result: Result<T>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => {
            let _ = env.throw_new("java/lang/IllegalStateException", format!("{error:#}"));
            T::default()
        }
    }
}

fn parse_revision(revision: jlong) -> Result<u64> {
    u64::try_from(revision).map_err(|_| anyhow::anyhow!("Mute revision must be non-negative"))
}

#[no_mangle]
pub extern "system" fn Java_dev_oddlymic_NativeBridge_startTransportWithRevision(
    mut env: JNIEnv,
    _: JClass,
    host: JString,
    port: jint,
    key: JString,
    transport: jint,
    auto_discover: jboolean,
    muted: jboolean,
    mute_revision: jlong,
) -> jlong {
    let result = (|| -> Result<i64> {
        let revision = parse_revision(mute_revision)?;
        let host: String = env.get_string(&host)?.into();
        let key: String = env.get_string(&key)?.into();
        ensure!((1..=65535).contains(&port), "Port must be 1..65535");
        let transport = match transport {
            1 => Transport::Tcp,
            2 => Transport::Udp,
            3 => Transport::Opus,
            _ => anyhow::bail!("Unsupported transport mode"),
        };
        let address = if host.trim().is_empty() && auto_discover != 0 {
            None
        } else {
            Some(SocketAddr::new(host.parse::<IpAddr>()?, port as u16))
        };
        let sender = AudioSender::start_config_with_revision(
            SenderConfig {
                address,
                transport,
                discovery: (auto_discover != 0).then(discovery::broadcast_target),
                muted: muted != 0,
            },
            parse_key(&key)?,
            revision,
        )?;
        let handle = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
        senders()
            .lock()
            .map_err(|_| anyhow::anyhow!("Sender lock poisoned"))?
            .insert(handle, sender);
        Ok(handle)
    })();
    report(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_dev_oddlymic_NativeBridge_parsePairing(
    mut env: JNIEnv,
    _: JClass,
    text: JString,
) -> jstring {
    let result = (|| -> Result<jstring> {
        let text: String = env.get_string(&text)?.into();
        let parsed = Invitation::parse(&text)?;
        Ok(env.new_string(parsed.encode())?.into_raw())
    })();
    report(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_dev_oddlymic_NativeBridge_validateSettings(
    mut env: JNIEnv,
    _: JClass,
    host: JString,
    port: jint,
    key: JString,
    auto_discover: jboolean,
) {
    let result = (|| -> Result<()> {
        let host: String = env.get_string(&host)?.into();
        let key: String = env.get_string(&key)?.into();
        ensure!((1..=65535).contains(&port), "Port must be 1..65535");
        if !host.is_empty() || auto_discover == 0 {
            validate_host(host.parse::<IpAddr>()?)?;
        }
        parse_key(&key)?;
        Ok(())
    })();
    report(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_dev_oddlymic_NativeBridge_inspectDiscovery(
    mut env: JNIEnv,
    _: JClass,
    host: JString,
    key: JString,
    auto_discover: jboolean,
) -> jstring {
    let result = (|| -> Result<jstring> {
        let host: String = env.get_string(&host)?.into();
        let key: String = env.get_string(&key)?.into();
        let result = discovery_check::check(&host, &key, auto_discover != 0)?;
        Ok(env.new_string(result)?.into_raw())
    })();
    report(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_dev_oddlymic_NativeBridge_setMuted(
    mut env: JNIEnv,
    _: JClass,
    handle: jlong,
    muted: jboolean,
) {
    let result = (|| -> Result<()> {
        let handles = senders()
            .lock()
            .map_err(|_| anyhow::anyhow!("Sender lock poisoned"))?;
        handles
            .get(&handle)
            .ok_or_else(|| anyhow::anyhow!("Unknown sender handle"))?
            .set_muted(muted != 0);
        Ok(())
    })();
    report(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_dev_oddlymic_NativeBridge_setMutedRevision(
    mut env: JNIEnv,
    _: JClass,
    handle: jlong,
    muted: jboolean,
    revision: jlong,
) -> jboolean {
    let result = (|| -> Result<jboolean> {
        let revision = parse_revision(revision)?;
        let handles = senders()
            .lock()
            .map_err(|_| anyhow::anyhow!("Sender lock poisoned"))?;
        // A concurrent stop() removes the handle before dropping the sender;
        // ignore benign post-close mute updates so UI commits never fail.
        let Some(sender) = handles.get(&handle) else {
            return Ok(0);
        };
        Ok(jboolean::from(
            sender.set_muted_revision(muted != 0, revision),
        ))
    })();
    report(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_dev_oddlymic_NativeBridge_push(
    mut env: JNIEnv,
    _: JClass,
    handle: jlong,
    samples: JShortArray,
) {
    let result = (|| -> Result<()> {
        ensure!(
            env.get_array_length(&samples)? as usize == FRAME_SAMPLES,
            "Expected a 480-sample frame"
        );
        let mut frame = [0; FRAME_SAMPLES];
        env.get_short_array_region(&samples, 0, &mut frame)?;
        let handles = senders()
            .lock()
            .map_err(|_| anyhow::anyhow!("Sender lock poisoned"))?;
        let sender = handles
            .get(&handle)
            .ok_or_else(|| anyhow::anyhow!("Unknown sender handle"))?;
        sender.submit(frame);
        Ok(())
    })();
    report(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_dev_oddlymic_NativeBridge_pushRevision(
    mut env: JNIEnv,
    _: JClass,
    handle: jlong,
    samples: JShortArray,
    expected_revision: jlong,
) -> jboolean {
    let result = (|| -> Result<jboolean> {
        let revision = parse_revision(expected_revision)?;
        ensure!(
            env.get_array_length(&samples)? as usize == FRAME_SAMPLES,
            "Expected a 480-sample frame"
        );
        let mut frame = [0; FRAME_SAMPLES];
        env.get_short_array_region(&samples, 0, &mut frame)?;
        let handles = senders()
            .lock()
            .map_err(|_| anyhow::anyhow!("Sender lock poisoned"))?;
        let sender = handles
            .get(&handle)
            .ok_or_else(|| anyhow::anyhow!("Unknown sender handle"))?;
        Ok(jboolean::from(sender.submit_revision(frame, revision)))
    })();
    report(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_dev_oddlymic_NativeBridge_status(
    mut env: JNIEnv,
    _: JClass,
    handle: jlong,
) -> jstring {
    let result = (|| -> Result<jstring> {
        let state = {
            let handles = senders()
                .lock()
                .map_err(|_| anyhow::anyhow!("Sender lock poisoned"))?;
            let sender = handles
                .get(&handle)
                .ok_or_else(|| anyhow::anyhow!("Unknown sender handle"))?;
            sender.status()
        };
        Ok(env
            .new_string(format!(
                "{} | sent={} dropped={} retries={}",
                state.message, state.frames_sent, state.dropped_frames, state.reconnects
            ))?
            .into_raw())
    })();
    report(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_dev_oddlymic_NativeBridge_stop(
    mut env: JNIEnv,
    _: JClass,
    handle: jlong,
) {
    let result = (|| -> Result<()> {
        let sender = senders()
            .lock()
            .map_err(|_| anyhow::anyhow!("Sender lock poisoned"))?
            .remove(&handle);
        // Drop outside the registry lock because shutdown can wait for a socket timeout.
        drop(sender);
        Ok(())
    })();
    report(&mut env, result)
}
