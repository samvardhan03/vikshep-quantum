//! The trait a state-vector backend implements (`spec/VQS-1.md` section 11).
//!
//! A backend owns one state and applies operations to it. Only `reset`,
//! `load`, `apply` and `read` are required; the measurement functions have
//! default implementations that copy the state to the host and run the
//! reference kernels. A backend MAY override them for speed, and its results
//! MUST then have the same bytes as the defaults.

use crate::arith::C32;
use crate::driver::Driver;
use crate::error::QError;
use crate::pauli::PauliString;
use crate::reference::{self, SumTree};

/// A state-vector backend.
pub trait StateBackend {
    /// Short backend name, for example `cpu`.
    fn name(&self) -> &str;

    /// Number of qubits of the current state.
    fn n_qubits(&self) -> u32;

    /// Replace the state by `|0...0>` on `n_qubits` qubits.
    fn reset(&mut self, n_qubits: u32) -> Result<(), QError>;

    /// Replace the state by `amplitudes` (`2 * 2^n` finite binary32 values,
    /// real and imaginary parts interleaved). The backend flushes every
    /// component and does not normalize.
    fn load(&mut self, n_qubits: u32, amplitudes: &[f32]) -> Result<(), QError>;

    /// Apply a flushed, validated matrix to `targets` where all `controls`
    /// are 1 (VQS-1 section 5).
    fn apply(&mut self, matrix: &[C32], targets: &[u32], controls: &[u32]) -> Result<(), QError>;

    /// Copy the state to the host.
    fn read(&self) -> Result<Vec<f32>, QError>;

    /// The kernel module that drives the device this backend computes on,
    /// when it computes on one and the module is known. The simulator
    /// records it in `execution.driver` of the run manifest (VQS-1 section
    /// 10.3), which no hash covers. The default is `None`: a backend that
    /// does not use a device, such as the CPU reference, records nothing.
    fn driver(&self) -> Option<Driver> {
        None
    }

    /// Probability of every basis state (VQS-1 section 7.1).
    fn probabilities(&self) -> Result<Vec<f32>, QError> {
        Ok(reference::probabilities(&self.read()?))
    }

    /// Squared norm: the root of the probability tree (VQS-1 section 7.2).
    fn norm_sq(&self) -> Result<f32, QError> {
        Ok(reference::norm_sq_of(&self.read()?))
    }

    /// Draw `shots` basis states (VQS-1 section 8).
    fn sample(&self, master_seed: u64, stream_id: u64, shots: u64) -> Result<Vec<u64>, QError> {
        let state = self.read()?;
        let tree = SumTree::of_state(&state)?;
        reference::sample(&state, &tree, master_seed, stream_id, shots)
    }

    /// Expectation value of a Pauli string (VQS-1 section 9).
    fn expectation(&self, pauli: &PauliString) -> Result<f32, QError> {
        if pauli.n_qubits() != self.n_qubits() {
            return Err(QError::QubitMismatch {
                circuit: pauli.n_qubits(),
                state: self.n_qubits(),
            });
        }
        Ok(reference::expectation_pauli(&self.read()?, pauli))
    }
}

impl<T: StateBackend + ?Sized> StateBackend for Box<T> {
    fn name(&self) -> &str {
        (**self).name()
    }
    fn n_qubits(&self) -> u32 {
        (**self).n_qubits()
    }
    fn reset(&mut self, n_qubits: u32) -> Result<(), QError> {
        (**self).reset(n_qubits)
    }
    fn load(&mut self, n_qubits: u32, amplitudes: &[f32]) -> Result<(), QError> {
        (**self).load(n_qubits, amplitudes)
    }
    fn apply(&mut self, matrix: &[C32], targets: &[u32], controls: &[u32]) -> Result<(), QError> {
        (**self).apply(matrix, targets, controls)
    }
    fn read(&self) -> Result<Vec<f32>, QError> {
        (**self).read()
    }
    fn driver(&self) -> Option<Driver> {
        (**self).driver()
    }
    fn probabilities(&self) -> Result<Vec<f32>, QError> {
        (**self).probabilities()
    }
    fn norm_sq(&self) -> Result<f32, QError> {
        (**self).norm_sq()
    }
    fn sample(&self, master_seed: u64, stream_id: u64, shots: u64) -> Result<Vec<u64>, QError> {
        (**self).sample(master_seed, stream_id, shots)
    }
    fn expectation(&self, pauli: &PauliString) -> Result<f32, QError> {
        (**self).expectation(pauli)
    }
}

impl<T: StateBackend + ?Sized> StateBackend for &mut T {
    fn name(&self) -> &str {
        (**self).name()
    }
    fn n_qubits(&self) -> u32 {
        (**self).n_qubits()
    }
    fn reset(&mut self, n_qubits: u32) -> Result<(), QError> {
        (**self).reset(n_qubits)
    }
    fn load(&mut self, n_qubits: u32, amplitudes: &[f32]) -> Result<(), QError> {
        (**self).load(n_qubits, amplitudes)
    }
    fn apply(&mut self, matrix: &[C32], targets: &[u32], controls: &[u32]) -> Result<(), QError> {
        (**self).apply(matrix, targets, controls)
    }
    fn read(&self) -> Result<Vec<f32>, QError> {
        (**self).read()
    }
    fn driver(&self) -> Option<Driver> {
        (**self).driver()
    }
    fn probabilities(&self) -> Result<Vec<f32>, QError> {
        (**self).probabilities()
    }
    fn norm_sq(&self) -> Result<f32, QError> {
        (**self).norm_sq()
    }
    fn sample(&self, master_seed: u64, stream_id: u64, shots: u64) -> Result<Vec<u64>, QError> {
        (**self).sample(master_seed, stream_id, shots)
    }
    fn expectation(&self, pauli: &PauliString) -> Result<f32, QError> {
        (**self).expectation(pauli)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A backend on a pretend device, with only the required methods besides
    /// `driver`.
    struct OnDevice(Option<Driver>);

    impl StateBackend for OnDevice {
        fn name(&self) -> &str {
            "device"
        }
        fn n_qubits(&self) -> u32 {
            0
        }
        fn reset(&mut self, _: u32) -> Result<(), QError> {
            Ok(())
        }
        fn load(&mut self, _: u32, _: &[f32]) -> Result<(), QError> {
            Ok(())
        }
        fn apply(&mut self, _: &[C32], _: &[u32], _: &[u32]) -> Result<(), QError> {
            Ok(())
        }
        fn read(&self) -> Result<Vec<f32>, QError> {
            Ok(Vec::new())
        }
        fn driver(&self) -> Option<Driver> {
            self.0.clone()
        }
    }

    /// A backend that does not override `driver`.
    struct NoDevice;

    impl StateBackend for NoDevice {
        fn name(&self) -> &str {
            "none"
        }
        fn n_qubits(&self) -> u32 {
            0
        }
        fn reset(&mut self, _: u32) -> Result<(), QError> {
            Ok(())
        }
        fn load(&mut self, _: u32, _: &[f32]) -> Result<(), QError> {
            Ok(())
        }
        fn apply(&mut self, _: &[C32], _: &[u32], _: &[u32]) -> Result<(), QError> {
            Ok(())
        }
        fn read(&self) -> Result<Vec<f32>, QError> {
            Ok(Vec::new())
        }
    }

    fn nvidia_rs() -> Driver {
        Driver {
            module: "nvidia_rs".into(),
            version: Some("0.3.1".into()),
            srcversion: None,
        }
    }

    /// Calls `driver` through the impl for `B`, not through auto-deref.
    fn driver_of<B: StateBackend>(backend: B) -> Option<Driver> {
        backend.driver()
    }

    #[test]
    fn the_default_is_no_driver() {
        assert_eq!(NoDevice.driver(), None);
    }

    #[test]
    fn a_boxed_backend_forwards_driver() {
        let boxed: Box<dyn StateBackend> = Box::new(OnDevice(Some(nvidia_rs())));
        assert_eq!(driver_of(boxed), Some(nvidia_rs()));
        let boxed: Box<dyn StateBackend> = Box::new(OnDevice(None));
        assert_eq!(driver_of(boxed), None);
        let boxed: Box<dyn StateBackend> = Box::new(NoDevice);
        assert_eq!(driver_of(boxed), None);
        // Boxes of boxes.
        let nested: Box<Box<dyn StateBackend>> = Box::new(Box::new(OnDevice(Some(nvidia_rs()))));
        assert_eq!(driver_of(nested), Some(nvidia_rs()));
    }

    #[test]
    fn a_borrowed_backend_forwards_driver() {
        let mut concrete = OnDevice(Some(nvidia_rs()));
        assert_eq!(driver_of(&mut concrete), Some(nvidia_rs()));
        let borrowed: &mut dyn StateBackend = &mut concrete;
        assert_eq!(driver_of(borrowed), Some(nvidia_rs()));
        let mut none = NoDevice;
        assert_eq!(driver_of(&mut none), None);
        // A borrowed box.
        let mut boxed: Box<dyn StateBackend> = Box::new(OnDevice(Some(nvidia_rs())));
        assert_eq!(driver_of(&mut boxed), Some(nvidia_rs()));
    }
}
