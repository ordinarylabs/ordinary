// todo: all the ugly stuff will be generated, into the .ordinary/gen dir
// todo: and imported only as a clean interaction surface for action writers
// todo: to interact with.

// !! the generated package code will have features for each function so that
// !! the ones a given action does not have access to get ignored at build time.

use std::error::Error;

unsafe extern "C" {
    fn host_get_input() -> i64;
    fn host_set_output(ptr: i32, len: i32) -> i32;

    fn host_auth_set_token_claims(ptr: i32, len: i32) -> i32;

    fn host_storage_insert(ptr: i32, len: i32) -> i64;
    fn host_storage_insert_child(ptr: i32, len: i32) -> i64;
    // fn host_storage_update(ptr: i32, len: i32) -> i64;
    // fn host_storage_delete(ptr: i32, len: i32) -> i64;

    // fn host_storage_get(ptr: i32, len: i32) -> i64;
    // fn host_storage_query(ptr: i32, len: i32) -> i64;
    // fn host_storage_search(ptr: i32, len: i32) -> i64;

    // fn host_integration(ptr: i32, len: i32) -> i64;
    // fn host_action(ptr: i32, len: i32) -> i64;
}

/// exposes memory allocation functionality to host.
/// must be exported by your plugin bin.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buf: Vec<u8> = Vec::with_capacity(len);

    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);

    ptr
}

/// gets the plugin input from the host.
/// must always be the first thing called.
pub fn recv_in() -> Result<Option<Vec<u8>>, Box<dyn Error>> {
    let input = unsafe { host_get_input() };

    if input == 0 {
        return Ok(None);
    }

    let input_ptr = (input >> 32) as i32;
    let input_len = input as i32;

    let input = unsafe {
        Vec::from_raw_parts(input_ptr as *mut u8, input_len as usize, input_len as usize)
    };

    Ok(Some(input))
}

/// sets the output value for the plugin.
/// must always be the last thing called.
pub fn send_out(output: Option<Vec<u8>>) -> Result<(), Box<dyn Error>> {
    let res = match output {
        Some(mut output) => {
            let output_len = output.len();
            let output_ptr = output.as_mut_ptr();

            std::mem::forget(output);
            unsafe { host_set_output(output_ptr as i32, output_len as i32) }
        }
        None => unsafe { host_set_output(1, 0) },
    };

    if res == 1 {
        Ok(())
    } else {
        Err("failed to write to output".into())
    }
}

pub fn auth_set_token_claims(username: &str, claims: &[u8]) -> Result<(), Box<dyn Error>> {
    let mut builder = flexbuffers::Builder::default();
    let mut req = builder.start_vector();

    req.push(username);
    req.push(claims);
    req.end_vector();

    let mut req = builder.view().to_vec();

    let len = req.len();
    let ptr = req.as_mut_ptr();

    std::mem::forget(req);

    unsafe { host_auth_set_token_claims(ptr as i32, len as i32) };

    Ok(())
}

pub fn storage_insert(model_idx: u8, payload: &[u8]) -> Result<[u8; 16], Box<dyn Error>> {
    let mut builder = flexbuffers::Builder::default();
    let mut req = builder.start_vector();

    req.push(model_idx);
    req.push(payload);
    req.end_vector();

    let mut req = builder.view().to_vec();

    let len = req.len();
    let ptr = req.as_mut_ptr();

    std::mem::forget(req);

    let uuid = unsafe { host_storage_insert(ptr as i32, len as i32) };

    let uuid_ptr = (uuid >> 32) as i32;
    let uuid_len = uuid as i32;

    let uuid =
        unsafe { Vec::from_raw_parts(uuid_ptr as *mut u8, uuid_len as usize, uuid_len as usize) };

    let mut out = [0u8; 16];
    out[0..16].copy_from_slice(&uuid[..]);

    Ok(out)
}

pub fn storage_insert_child(
    parent_idx: u8,
    parent_uuid: &[u8],
    child_idx: u8,
    payload: &[u8],
) -> Result<[u8; 16], Box<dyn Error>> {
    let mut builder = flexbuffers::Builder::default();
    let mut req = builder.start_vector();

    req.push(parent_idx);
    req.push(parent_uuid);
    req.push(child_idx);
    req.push(payload);
    req.end_vector();

    let mut req = builder.view().to_vec();

    let len = req.len();
    let ptr = req.as_mut_ptr();

    std::mem::forget(req);

    let uuid = unsafe { host_storage_insert_child(ptr as i32, len as i32) };

    let uuid_ptr = (uuid >> 32) as i32;
    let uuid_len = uuid as i32;

    let uuid =
        unsafe { Vec::from_raw_parts(uuid_ptr as *mut u8, uuid_len as usize, uuid_len as usize) };

    let mut out = [0u8; 16];
    out[0..16].copy_from_slice(&uuid[..]);

    Ok(out)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Option<Vec<u8>> = recv_in()?;

    if let Some(args) = args {
        let root = flexbuffers::Reader::get_root(&args[..])?;

        let username = root.as_vector().idx(0).as_str();

        let mut user = flexbuffers::Builder::default();
        let mut user_vec = user.start_vector();

        user_vec.push(username);
        user_vec.end_vector();

        let uuid = storage_insert(0, user.view())?;

        let mut claims = flexbuffers::Builder::default();
        let mut claims_vec = claims.start_vector();

        claims_vec.push(&uuid[..]);
        claims_vec.end_vector();

        auth_set_token_claims(username, claims.view())?;
    }

    let mut builder = flexbuffers::Builder::default();
    builder.build_singleton(());

    send_out(Some(builder.view().to_vec()))
}
