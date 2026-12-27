//! `run --watch`: the page, and everybody who should not get it.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpStream, UdpSocket};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use common::Directory;

/// A mechanism with an input, whatever drives it.
const DRIVEN: &str = "component driven
  inputs
    torque = {0, 'N*m'};
  end
  components
    robot = arm;
    source = foundation.mechanical.sources.torque;
    frame = foundation.mechanical.rotational.reference;
  end
  connections
    connect(torque, source.S);
    connect(source.R, robot.motor);
    connect(source.C, frame.W);
  end
end";
const ARM: &str = "mechanism arm
  nodes
    motor = foundation.mechanical.rotational.rotational;
  end
  bodies
    rod = block({1, 'kg'}, {[0.5 0.05 0.05], 'm'}, at = {[0.25 0 0], 'm'});
  end
  joints
    hinge = revolute(ground, rod, [0 -1 0], damping = {0.1, 'N*m*s/rad'});
  end
  ports
    motor = joint(hinge);
  end
end";

struct Run {
    child: Child,
    errors: BufReader<std::process::ChildStderr>,
    address: SocketAddr,
    path: String,
}

/// Nothing goes on after a test, whatever happened.
impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Run {
    fn start(here: &Directory, more: &[&str]) -> Self {
        let mut command = here.command();
        command.args(["run", ".", "driven", "--watch"]).args(more);
        let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let mut errors = BufReader::new(child.stderr.take().unwrap());
        let mut seen = String::new();
        let link = loop {
            let mut line = String::new();
            assert!(errors.read_line(&mut line).unwrap() > 0, "{seen}");
            if let Some((_, rest)) = line.split_once("http://") {
                break rest.split(' ').next().unwrap().to_owned();
            }
            seen += &line;
        };
        let (host, path) = link.split_once('/').unwrap();
        let address: SocketAddr = host.parse().unwrap();
        assert_eq!(address.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
        // 128 bits.
        assert_eq!((path.len(), path.ends_with('/')), (33, true), "{path}");
        Self { child, errors, address, path: format!("/{path}") }
    }

    /// The answer to anything.
    fn raw(&self, text: &str) -> String {
        let mut stream = TcpStream::connect(self.address).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        stream.write_all(text.as_bytes()).unwrap();
        stream.shutdown(Shutdown::Write).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    fn get(&self, rest: &str, fields: &str) -> String {
        let (path, host) = (&self.path, self.address);
        self.raw(&format!("GET {path}{rest} HTTP/1.1\r\nHost: {host}\r\n{fields}\r\n"))
    }

    fn next(&self, after: u64) -> serde_json::Value {
        let answer = self.get(&format!("next?after={after}"), "Sec-Fetch-Site: same-origin\r\n");
        assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
        serde_json::from_str(answer.split_once("\r\n\r\n").unwrap().1).unwrap()
    }

    /// A wish of the page.
    fn wish(&self, body: &str) -> String {
        self.wish_from(body, &format!("Origin: http://{}\r\n", self.address))
    }

    fn wish_from(&self, body: &str, fields: &str) -> String {
        let (path, host, length) = (&self.path, self.address, body.len());
        self.raw(&format!(
            "POST {path}do HTTP/1.1\r\nHost: {host}\r\n{fields}Content-Length: {length}\r\n\r\n{body}"
        ))
    }

    /// Follows the run like a page. Returns the times of the pictures.
    fn follow(&self) -> Vec<f64> {
        let (mut after, mut times) = (0, Vec::new());
        let mut stream = BufReader::new(TcpStream::connect(self.address).unwrap());
        loop {
            let (path, host) = (&self.path, self.address);
            let text = format!("GET {path}next?after={after} HTTP/1.1\r\nHost: {host}\r\n\r\n");
            stream.get_mut().write_all(text.as_bytes()).unwrap();
            let mut length = 0;
            loop {
                let mut line = String::new();
                stream.read_line(&mut line).unwrap();
                if let Some(own) = line.strip_prefix("Content-Length: ") {
                    length = own.trim().parse().unwrap();
                }
                if line.trim().is_empty() {
                    break;
                }
            }
            let mut body = vec![0; length];
            stream.read_exact(&mut body).unwrap();
            let own: serde_json::Value = serde_json::from_slice(&body).unwrap();
            let number = own["number"].as_u64().unwrap();
            if number > after {
                after = number;
                times.push(own["time"].as_f64().unwrap());
            }
            if own["over"] == true {
                return times;
            }
        }
    }

    /// Waits for the end. Returns the exit code and what was said.
    fn end(mut self) -> (Option<i32>, String) {
        let mut text = String::new();
        self.errors.read_to_string(&mut text).unwrap();
        let mut output = String::new();
        self.child.stdout.take().unwrap().read_to_string(&mut output).unwrap();
        (self.child.wait().unwrap().code(), text + &output)
    }
}

fn here() -> Directory {
    Directory::with(&[("driven.scape", DRIVEN), ("arm.scape", ARM)])
}

#[track_caller]
fn is_nothing(answer: &str) {
    let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((answer, ""));
    let refused = head.is_empty() || head.starts_with("HTTP/1.1 404 Not Found\r\n");
    assert!(refused && body.is_empty(), "{answer}");
    assert!(!head.to_lowercase().contains("access-control"), "{answer}");
}

#[test]
fn a_page_follows_a_run_and_ends_with_it() {
    let here = here();
    let run =
        Run::start(&here, &["--stop", "1", "--plot", "robot.hinge.*", "--pace", "4", "--summary"]);
    let page = run.get("", "Sec-Fetch-Site: none\r\n");
    assert!(page.starts_with("HTTP/1.1 200 OK\r\n") && page.contains("text/html"), "{page}");
    assert!(page.contains("connect-src 'self'") && !page.contains("{{"), "{page}");
    assert!(page.contains("\"name\":\"robot.hinge.q\"") && page.contains("\"name\":\"torque\""));
    let begin = Instant::now();
    let times = run.follow();
    // The run waited for the page and then kept its pace.
    assert!(begin.elapsed() > Duration::from_millis(200), "{:?}", begin.elapsed());
    assert!(times.len() > 3 && times.is_sorted() && times[0] < 0.5, "{times:?}");
    assert_eq!(times.last(), Some(&1.0));
    let address = run.address;
    let (code, text) = run.end();
    assert_eq!(code, Some(0), "{text}");
    // The table is written only if somebody wants it.
    assert!(text.contains("steps") && !text.contains("robot.hinge.q"), "{text}");
    assert!(TcpStream::connect(address).is_err());
}

#[test]
fn nobody_else_gets_anything() {
    let here = here();
    let run = Run::start(&here, &["--stop", "1000", "--pace", "1"]);
    let (path, own) = (run.path.clone(), run.address);
    let port = own.port();
    assert!(run.next(0)["time"].is_number());
    let paths = [path.clone(), format!("{path}next?after=0")];
    for path in &paths {
        // The link without its secret, or with another one.
        let mut other = path.clone().into_bytes();
        other[1] = if other[1] == b'0' { b'1' } else { b'0' };
        let other = String::from_utf8(other).unwrap();
        for wrong in [
            "/",
            "",
            "/next?after=0",
            &other,
            &path[1..],
            &path[..20],
            &format!("http://{own}{path}"),
        ] {
            is_nothing(&run.raw(&format!("GET {wrong} HTTP/1.1\r\nHost: {own}\r\n\r\n")));
        }
        // A name that somebody made to point to this computer, and none or two.
        for host in [
            format!("Host: elsewhere.example:{port}\r\n"),
            format!("Host: localhost:{port}\r\n"),
            "Host: 127.0.0.1\r\n".to_owned(),
            format!("Host: {own}.elsewhere.example\r\n"),
            String::new(),
            format!("Host: {own}\r\nHost: elsewhere.example\r\n"),
        ] {
            is_nothing(&run.raw(&format!("GET {path} HTTP/1.1\r\n{host}\r\n")));
        }
        // Another page, even one that knows the link or comes from this computer.
        for from in [
            "Origin: https://elsewhere.example\r\n",
            "Origin: null\r\n",
            "Origin: http://127.0.0.1:1\r\n",
            &format!("Origin: https://{own}\r\n"),
            &format!("Origin: http://{own}\r\nOrigin: null\r\n"),
            "Sec-Fetch-Site: cross-site\r\n",
            "Sec-Fetch-Site: same-site\r\n",
        ] {
            is_nothing(&run.raw(&format!("GET {path} HTTP/1.1\r\nHost: {own}\r\n{from}\r\n")));
        }
        is_nothing(&run.raw(&format!("OPTIONS {path} HTTP/1.1\r\nHost: {own}\r\n\r\n")));
    }
    // Nobody else changes anything either.
    let pause = "{\"paused\":true}";
    is_nothing(&run.wish_from(pause, ""));
    is_nothing(&run.wish_from(pause, "Origin: null\r\n"));
    is_nothing(&run.wish_from(pause, "Origin: https://elsewhere.example\r\n"));
    assert_eq!(run.next(0)["state"], "running");

    // Another computer comes from another address. No packet is sent for this.
    let socket = UdpSocket::bind("0.0.0.0:0").unwrap();
    let outside = socket.connect("192.0.2.1:9").and_then(|()| socket.local_addr());
    if let Ok(outside) = outside.map(|own| own.ip())
        && !outside.is_loopback()
        && !outside.is_unspecified()
    {
        let address = SocketAddr::new(outside, port);
        assert!(TcpStream::connect_timeout(&address, Duration::from_secs(2)).is_err());
    }
}

#[test]
fn nonsense_does_not_disturb_a_run() {
    let here = here();
    let run = Run::start(&here, &["--stop", "1000", "--pace", "1"]);
    let long = format!("GET / HTTP/1.1\r\nX: {}", "a".repeat(100_000));
    let own = run.address;
    let much = format!(
        "POST {}do HTTP/1.1\r\nHost: {own}\r\nOrigin: http://{own}\r\nContent-Length: 99999\r\n\r\n",
        run.path
    );
    for text in [
        "",
        "\r\n\r\n",
        "GET\r\n\r\n",
        "\u{fc}\r\n\r\n",
        "GET / HTTP/1.1\r\nno field\r\n\r\n",
        &much,
    ] {
        is_nothing(&run.raw(text));
    }
    // The rest of a request that is too long is not read.
    let mut stream = TcpStream::connect(own).unwrap();
    let _ = stream.write_all(long.as_bytes());
    // Who says nothing keeps nobody else away.
    let silent: Vec<TcpStream> = (0..20).map(|_| TcpStream::connect(own).unwrap()).collect();
    for body in [
        "",
        "[]",
        "{}",
        "{\"paused\":1}",
        "{\"pace\":0}",
        "{\"pace\":\"x\"}",
        "{\"name\":\"nothing\",\"value\":1}",
        "{\"name\":\"torque\",\"value\":1,\"unit\":\"m\"}",
        "{\"stop\":false}",
        "{\"name\":\"torque\"}",
    ] {
        let answer = run.wish(body);
        assert!(answer.starts_with("HTTP/1.1 400 Bad Request\r\n"), "{body}: {answer}");
        assert!(!answer.split_once("\r\n\r\n").unwrap().1.is_empty(), "{body}");
    }
    assert!(run.next(0)["time"].is_number());
    drop(silent);
}

#[test]
fn a_reader_steers_a_run_that_can_be_repeated() {
    let here = here();
    let output = ["--stop", "50", "--save-changes", "a.csv", "-o", "a.csv.csv", "--pace", "2"];
    let run = Run::start(&here, &output);
    let good = |answer: String| assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
    let wait = |until: &dyn Fn(&serde_json::Value) -> bool| {
        let begin = Instant::now();
        loop {
            let own = run.next(0);
            if until(&own) {
                return own["time"].as_f64().unwrap();
            }
            // Each request here is a connection, and there are not many ports.
            std::thread::sleep(Duration::from_millis(20));
            assert!(begin.elapsed() < Duration::from_secs(20), "{own}");
        }
    };
    let first = wait(&|own| own["time"].as_f64() > Some(0.2));
    good(run.wish("{\"name\":\"torque\",\"value\":2,\"unit\":\"N*m\"}"));
    wait(&|own| own["time"].as_f64() > Some(first + 0.3));
    good(run.wish("{\"paused\":true}"));
    let time = wait(&|own| own["state"] == "paused");
    // A page that is loaded again shows the value that counts.
    assert_eq!(
        run.next(0)["inputs"],
        serde_json::json!({ "torque": { "value": 2.0, "unit": "N*m" } })
    );
    assert_eq!(run.next(0)["pace"], 2.0);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(run.next(0)["time"].as_f64(), Some(time));
    good(run.wish("{\"name\":\"torque\",\"value\":-1000,\"unit\":\"N*mm\"}"));
    good(run.wish("{\"paused\":false}"));
    wait(&|own| own["time"].as_f64() > Some(time + 0.3));
    good(run.wish("{\"pace\":null}"));
    run.follow();
    let (code, text) = run.end();
    assert_eq!(code, Some(0), "{text}");
    let changes = here.read("a.csv");
    assert_eq!(changes.lines().count(), 3, "{changes}");
    assert!(changes.contains(",2.0,torque") && changes.contains(",-1.0,torque"), "{changes}");

    here.run(&["run", ".", "driven", "--stop", "50", "--changes", "a.csv", "-o", "b.csv"]).with(0);
    assert_eq!(here.read("a.csv.csv"), here.read("b.csv"));
    here.run(&["run", ".", "driven", "--stop", "50", "-o", "c.csv"]).with(0);
    assert_ne!(here.read("a.csv.csv"), here.read("c.csv"));
}

#[test]
fn a_reader_can_end_a_run() {
    let here = here();
    let run = Run::start(&here, &["--stop", "1e6", "--pace", "1", "-o", "a.csv"]);
    run.next(0);
    run.wish("{\"paused\":true}");
    assert!(run.wish("{\"stop\":true}").starts_with("HTTP/1.1 200 OK\r\n"));
    run.follow();
    let (code, text) = run.end();
    assert!(code == Some(0) && text.contains("the run was ended at"), "{text}");
    assert!(here.read("a.csv").starts_with("time"));
}

#[test]
fn options_that_make_no_sense_are_refused() {
    let here = here();
    here.write("swing.v", "module swing; endmodule");
    here.write(
        "still.scape",
        "component still\n  variables\n    x = 1;\n  end\n  equations\n    x == 1;\n  end\nend",
    );
    here.write("bad.csv", "time,value,name\nsoon,1,torque\n");
    here.write("late.csv", "time,value,name\n-1,1,torque\n");
    here.write("other.csv", "time,value,name\n1,1,arm\n");
    let run = |more: &[&str]| here.run(&[&["run", ".", "driven", "--stop", "0.1"], more].concat());
    for (more, part) in [
        (&["--pace", "1"][..], "only with `--watch`"),
        (&["--save-changes", "a"], "only with `--watch` or `--changes`"),
        (&["--watch", "--pace", "0"], "a positive number"),
        (&["--changes", "none.csv"], "cannot read `none.csv`"),
        (&["--changes", "bad.csv"], "line 2 of the changes"),
    ] {
        let done = run(more).with(2);
        assert!(done.errors.contains(part), "{done:?}");
    }
    // What never happens is not kept quiet.
    here.write("after.csv", "time,value,name\n0.05,1,torque\n0.1,2,torque\n3,3,torque\n");
    let done = run(&["--changes", "after.csv", "--save-changes", "done.csv"]).with(0);
    assert!(done.errors.contains("2 changes of `--changes` did not happen"), "{done:?}");
    assert_eq!(here.read("done.csv"), "time,value,name\n0.05,1.0,torque\n");
    for (file, part) in [("late.csv", "cannot change at -1"), ("other.csv", "neither an input")] {
        let done = run(&["--changes", file]).with(1);
        assert!(done.errors.contains(part), "{done:?}");
    }
    let done = run(&["--watch", "--plot", "nothing"]).with(1);
    assert!(done.errors.contains("nothing"), "{done:?}");
    let done = here.run(&["run", ".", "still", "--watch"]).with(2);
    assert!(done.errors.contains("no mechanism that `--watch` can show"), "{done:?}");
    let done = here.run(&["run", "swing.v", "--watch"]).with(2);
    assert!(done.errors.contains("digital Verilog"), "{done:?}");
}
