//! Takes messages from a program on this computer. As small as it can be: one at a time, no answers.

use super::Stop;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    time::Duration,
};

const LARGEST: usize = 1 << 20;
const PATIENCE: Duration = Duration::from_secs(2);

/// Hands over the body of every message until `stop` is set and [`wake`] was called.
pub fn serve(port: u16, stop: &Stop, mut each: impl FnMut(&[u8])) -> io::Result<()> {
    // Nobody but this computer can reach this address.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    for stream in listener.incoming() {
        if stop.is_set() {
            break;
        }
        // A broken message is the problem of whoever sent it.
        if let Ok(body) = stream.and_then(receive) {
            each(&body);
        }
    }
    Ok(())
}

/// Ends the waiting in [`serve`].
pub fn wake(port: u16) {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let _ = TcpStream::connect_timeout(&address, Duration::from_millis(200));
}

fn receive(mut stream: TcpStream) -> io::Result<Vec<u8>> {
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    let body = read(&mut BufReader::new((&stream).take(LARGEST as u64)))?;
    stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
    Ok(body)
}

fn read(input: &mut impl BufRead) -> io::Result<Vec<u8>> {
    let mut length = 0;
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap_or(0);
            }
        }
    }
    if length > LARGEST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; length];
    input.read_exact(&mut body)?;
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bodies_are_taken_out() {
        let read = |text: &str| read(&mut text.as_bytes());
        let message = "POST / HTTP/1.1\r\nHost: x\r\ncontent-length: 4\r\n\r\n{} \n rest";
        assert_eq!(read(message).unwrap(), b"{} \n");
        assert!(read("GET / HTTP/1.1\r\n\r\n").unwrap().is_empty());
        assert!(read("POST / HTTP/1.1\r\nContent-Length: 9\r\n\r\nshort").is_err());
        assert!(read("POST / HTTP/1.1\r\nContent-Length: 99999999\r\n\r\n").is_err());
    }
}
