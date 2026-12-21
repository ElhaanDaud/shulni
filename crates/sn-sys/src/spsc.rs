//! Bounded `#![no_std]` FIFO SPSC ring buffer for `RP2350` dual-core messaging (`G11`).

use core::fmt;

/// Error returned when pushing into a full [`SpscRing`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RingFull;

impl fmt::Display for RingFull {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SPSC ring buffer is full")
    }
}

impl core::error::Error for RingFull {}

/// Fixed-capacity FIFO single-producer single-consumer ring buffer.
#[derive(Clone, Debug)]
pub struct SpscRing<T: Copy, const CAP: usize> {
    buf: [Option<T>; CAP],
    head: usize,
    tail: usize,
    len: usize,
}

impl<T: Copy, const CAP: usize> Default for SpscRing<T, CAP> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Copy, const CAP: usize> SpscRing<T, CAP> {
    /// Creates an empty ring buffer with fixed capacity `CAP`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            buf: [None; CAP],
            head: 0,
            tail: 0,
            len: 0,
        }
    }

    /// Returns the fixed capacity `CAP`.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        CAP
    }

    /// Returns the number of queued elements.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Reports whether the ring contains zero elements.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Reports whether the ring is full.
    #[must_use]
    pub const fn is_full(&self) -> bool {
        self.len == CAP
    }

    /// Appends `value` at the tail, failing closed with [`RingFull`] when full.
    pub fn push(&mut self, value: T) -> Result<(), RingFull> {
        if CAP == 0 || self.len == CAP {
            return Err(RingFull);
        }
        self.buf[self.tail] = Some(value);
        self.tail = (self.tail + 1) % CAP;
        self.len += 1;
        Ok(())
    }

    /// Removes and returns the oldest queued element at the head.
    pub fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        let value = self.buf[self.head].take();
        self.head = (self.head + 1) % CAP;
        self.len -= 1;
        value
    }
}
