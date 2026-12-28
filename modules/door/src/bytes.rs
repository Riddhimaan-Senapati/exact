//! Byte arguments a host holds in typed buffers (LLP 1172.008 E3).
//!
//! A host can pass a large argument as a slice beside the JSON. The door checks
//! the length on the slice itself. No JSON value stands in for that buffer.
//!
//! In JSON, first-party modules use byte arrays. App-local modules use the plan’s
//! padded base64 text (LLP 1172.008.003 D3).

use crate::lease::{Admission, HostCoordinatorRegistry};
use crate::{CallContext, CallOrigin, DoorError, ModuleDoor};
use serde_json::Value as Json;
use std::collections::BTreeMap;

/// Byte buffers passed beside a call's JSON arguments, by argument name.
pub type ByteArgs<'a> = [(&'a str, &'a [u8])];

impl ModuleDoor {
    /// `admit_call` for an operation whose `Bytes` arguments the host holds in typed
    /// buffers: each named argument must be a top-level `Bytes` field absent from `args`,
    /// named once, and its length, read from the buffer, must be within `max_bytes`.
    #[allow(clippy::too_many_arguments)]
    pub fn admit_call_with_bytes(
        &mut self,
        coordinators: &mut HostCoordinatorRegistry,
        package_id: &str,
        operation_name: &str,
        args: &BTreeMap<String, Json>,
        bytes: &ByteArgs,
        owner: u64,
        origin: CallOrigin,
        user_activation: bool,
        foreground: bool,
    ) -> Result<(CallContext, Admission), DoorError> {
        let call = (package_id, operation_name, args, bytes);
        let gates = (user_activation, foreground, false);
        self.admit_traced(coordinators, call, owner, origin, gates, None, None)
    }
}

#[cfg(test)]
#[path = "bytes_tests.rs"]
mod tests;
