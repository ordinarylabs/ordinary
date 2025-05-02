/// generated code
use std::error::Error;

unsafe extern "C" {
    fn host_get_input() -> i64;
    fn host_set_output(ptr: i32, len: i32) -> i32;
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buf: Vec<u8> = Vec::with_capacity(len);

    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);

    ptr
}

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

use askama::Template;

#[derive(Template)]
#[template(path = "home.html")]
struct HomeHtmlTemplate {}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Option<Vec<u8>> = recv_in()?;

    let rendered = HomeHtmlTemplate {}.render()?;

    send_out(Some(rendered.as_bytes().to_vec()))
}
