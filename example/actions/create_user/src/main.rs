use std::error::Error;

unsafe extern "C" {
    fn host_get_input() -> i64;
    fn host_set_output(ptr: i32, len: i32) -> i32;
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Option<Vec<u8>> = recv_in()?;

    if let Some(args) = args {
        let root = flexbuffers::Reader::get_root(&args[..])?;

        let username = root.as_str();

        println!("{}", username)
    }

    let mut builder = flexbuffers::Builder::default();
    builder.build_singleton(());

    send_out(Some(builder.view().to_vec()))
}
