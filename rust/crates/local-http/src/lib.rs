//! Общая политика для клиентов, которым доступно содержимое встреч.
use reqwest::{Url, blocking::Client};
use std::time::Duration;

pub const LOCAL_ONLY: &str = "Разрешён только локальный адрес (127.0.0.1, [::1] или localhost)";

pub fn validate(base: &str) -> Result<(), &'static str> {
    let url = Url::parse(base).map_err(|_| LOCAL_ONLY)?;
    if matches!(url.scheme(), "http" | "https")
        && matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"))
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
    {
        Ok(())
    } else {
        Err(LOCAL_ONLY)
    }
}

/// Даже локальный сервис не должен переслать запрос через редирект или прокси.
pub fn client(base: &str, timeout: Duration) -> Result<Client, String> {
    validate(base)?;
    Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve("localhost", ([127, 0, 0, 1], 0).into())
        .timeout(timeout)
        .build()
        .map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    #[test]
    fn only_local_origins() {
        for base in [
            "http://localhost:8080",
            "https://[::1]:8000/v1",
            "http://127.0.0.1",
        ] {
            assert_eq!(validate(base), Ok(()));
        }
        for base in [
            "https://localhost.example",
            "http://127.0.0.1@example.org",
            "http://192.168.1.1",
            "file:///tmp",
            "http://0.0.0.0",
            "",
        ] {
            assert_eq!(validate(base), Err(LOCAL_ONLY));
        }
    }

    #[test]
    fn redirect_does_not_forward_body() {
        let first = TcpListener::bind("127.0.0.1:0").unwrap();
        let second = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://localhost:{}", first.local_addr().unwrap().port());
        let target = second.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = first.accept().unwrap();
            let mut buf = [0; 1024];
            assert!(stream.read(&mut buf).unwrap() > 0);
            write!(stream, "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{target}/\r\nContent-Length: 0\r\n\r\n").unwrap();
        });
        let result = client(&url, Duration::from_secs(2))
            .unwrap()
            .post(url)
            .body("demo")
            .send()
            .unwrap();
        server.join().unwrap();
        assert_eq!(result.status(), 307);
        second.set_nonblocking(true).unwrap();
        assert_eq!(
            second.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }
}
