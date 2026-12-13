use std::{
    fs::File,
    io::{self, Read},
    os::fd::{AsRawFd, OwnedFd},
    process::{ChildStderr, ChildStdout},
};

/// 每个任务由同一线程轮询两条管道，避免只读 stdout 导致 stderr 写满阻塞。
pub(super) struct Output([Pipe; 2]);

struct Pipe {
    name: &'static str,
    reader: File,
    eof: bool,
    pending: Vec<u8>,
    tail: String,
}

impl Output {
    pub fn new(stdout: ChildStdout, stderr: ChildStderr) -> Self {
        Self([
            Pipe::new("stdout", stdout.into()),
            Pipe::new("stderr", stderr.into()),
        ])
    }

    pub fn read(&mut self, finishing: bool, mut emit: impl FnMut(&'static str, String)) {
        // 退出时仅取管道中已就绪的数据；后台派生进程可能继承写端，不能一直等到 EOF。
        let rounds = if finishing { 128 } else { 1 };
        for _ in 0..rounds {
            let mut fds = self.0.each_ref().map(|pipe| libc::pollfd {
                fd: if pipe.eof {
                    -1
                } else {
                    pipe.reader.as_raw_fd()
                },
                events: libc::POLLIN,
                revents: 0,
            });
            // SAFETY: fds 是连续可写的 pollfd 数组，reader 在整个 poll 调用中保持打开。
            let ready = unsafe {
                libc::poll(
                    fds.as_mut_ptr(),
                    fds.len() as _,
                    if finishing { 0 } else { 80 },
                )
            };
            if ready < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            if ready <= 0 {
                break;
            }
            for (pipe, fd) in self.0.iter_mut().zip(fds) {
                if fd.revents != 0 {
                    let message = pipe.read();
                    if !message.is_empty() {
                        emit(pipe.name, message);
                    }
                }
            }
        }
        if finishing {
            for pipe in &mut self.0 {
                if !pipe.pending.is_empty() {
                    emit(
                        pipe.name,
                        String::from_utf8_lossy(&pipe.pending).into_owned(),
                    );
                }
            }
        }
    }

    pub fn detail(self, success: bool) -> String {
        let [out, err] = self.0;
        if success || err.tail.trim().is_empty() {
            out.tail.trim().into()
        } else {
            err.tail.trim().into()
        }
    }
}

impl Pipe {
    fn new(name: &'static str, fd: OwnedFd) -> Self {
        Self {
            name,
            reader: fd.into(),
            eof: false,
            pending: Vec::new(),
            tail: String::new(),
        }
    }

    fn read(&mut self) -> String {
        let mut buffer = [0; 16 * 1024];
        let count = match self.reader.read(&mut buffer) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return String::new(),
            Ok(0) | Err(_) => {
                self.eof = true;
                return String::new();
            }
            Ok(count) => count,
        };
        // 一个中文字符可能跨两次 read；只保留末尾不完整的编码，非法字节用替代字符显示。
        self.pending.extend_from_slice(&buffer[..count]);
        // 仅检查最后一个非续字节之后的片段，避免此前的无效字节遮蔽半个字符。
        let last = self
            .pending
            .iter()
            .rposition(|byte| byte & 0xc0 != 0x80)
            .unwrap_or_default();
        let incomplete = std::str::from_utf8(&self.pending[last..])
            .is_err_and(|error| error.error_len().is_none());
        let end = if incomplete { last } else { self.pending.len() };
        let message = String::from_utf8_lossy(&self.pending[..end]).into_owned();
        self.pending.drain(..end);
        // 完成通知只带少量末尾文本，不将全部输出再缓存一份。
        self.tail.push_str(&message);
        let start = self
            .tail
            .ceil_char_boundary(self.tail.len().saturating_sub(512));
        self.tail.drain(..start);
        message
    }
}
