use std::{io, os::windows::io::AsRawHandle, process::Child};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    },
};

pub struct ChildLifetime(HANDLE);

// The job handle has no thread affinity and is never accessed concurrently.
unsafe impl Send for ChildLifetime {}

impl ChildLifetime {
    pub fn bind(child: &Child) -> io::Result<Self> {
        fn io_error(error: windows::core::Error) -> io::Error {
            io::Error::other(error.to_string())
        }
        // The job is private and its handle is not inherited by the child.
        let job = Self(unsafe { CreateJobObjectW(None, None) }.map_err(io_error)?);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&limits) as u32,
            )
            .map_err(io_error)?;
            AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())).map_err(io_error)?;
        }
        Ok(job)
    }
}

impl Drop for ChildLifetime {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}
