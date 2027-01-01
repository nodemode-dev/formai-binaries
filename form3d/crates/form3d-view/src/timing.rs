use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use frg_core::host::Clock;

use crate::device::Gpu;

/// What the last frame cost: `cpu_ms` to upload, record and submit it, `gpu_ms` to draw it (from a frame or two
/// earlier; None where the adapter has no timer), the triangles sent and the draw calls made.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameTimings {
    pub cpu_ms: f32,
    pub gpu_ms: Option<f32>,
    pub triangles: u64,
    pub draws: u32,
}

const IDLE: u8 = 0;
const WRITTEN: u8 = 1;
const MAPPING: u8 = 2;
const READY: u8 = 3;
const LOST: u8 = 4;
const SLOTS: usize = 3;
const BYTES: u64 = 16;

struct Slot {
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
}

struct Queries {
    set: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    slots: Vec<Slot>,
    period: f32,
    now: Option<usize>,
}

pub(crate) struct FrameTimer {
    clock: Option<Clock>,
    last: FrameTimings,
    queries: Option<Queries>,
}

impl FrameTimer {
    pub fn new(gpu: &Gpu) -> FrameTimer {
        let device = gpu.device();
        let queries = (gpu.compute() && device.features().contains(wgpu::Features::TIMESTAMP_QUERY)).then(|| {
            let make = |usage: wgpu::BufferUsages| device.create_buffer(&wgpu::BufferDescriptor { label: Some("form3d-view timer"), size: BYTES, usage, mapped_at_creation: false });
            Queries {
                set: device.create_query_set(&wgpu::QuerySetDescriptor { label: Some("form3d-view timer"), ty: wgpu::QueryType::Timestamp, count: 2 }),
                resolved: make(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
                slots: (0..SLOTS).map(|_| Slot { buffer: make(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ), state: Arc::new(AtomicU8::new(IDLE)) }).collect(),
                period: gpu.queue().get_timestamp_period(),
                now: None,
            }
        });
        FrameTimer { clock: None, last: FrameTimings::default(), queries }
    }

    /// Starts a frame, and collects the GPU time of earlier ones without waiting for them.
    pub fn start(&mut self) {
        self.clock = Some(Clock::start());
        let Some(q) = &mut self.queries else { return };
        for slot in &q.slots {
            match slot.state.load(Ordering::Acquire) {
                WRITTEN => {
                    slot.state.store(MAPPING, Ordering::Release);
                    let state = slot.state.clone();
                    slot.buffer.map_async(wgpu::MapMode::Read, .., move |r| state.store(if r.is_ok() { READY } else { LOST }, Ordering::Release));
                }
                READY => {
                    if let Ok(view) = slot.buffer.get_mapped_range(..) {
                        let stamp = |at: usize| view.get(at..at + 8).and_then(|b| b.try_into().ok()).map_or(0, u64::from_le_bytes);
                        let (from, to) = (stamp(0), stamp(8));
                        self.last.gpu_ms = (from > 0 && to > from).then(|| ((to - from) as f64 * f64::from(q.period) / 1e6) as f32);
                    }
                    slot.buffer.unmap();
                    slot.state.store(IDLE, Ordering::Release);
                }
                LOST => slot.state.store(IDLE, Ordering::Release),
                _ => {}
            }
        }
        q.now = q.slots.iter().position(|s| s.state.load(Ordering::Acquire) == IDLE);
    }

    /// For the frame's first pass.
    pub fn first(&self) -> Option<wgpu::ComputePassTimestampWrites<'_>> {
        let q = self.queries.as_ref().filter(|q| q.now.is_some())?;
        Some(wgpu::ComputePassTimestampWrites { query_set: &q.set, beginning_of_pass_write_index: Some(0), end_of_pass_write_index: None })
    }

    /// For the frame's last pass.
    pub fn last(&self) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let q = self.queries.as_ref().filter(|q| q.now.is_some())?;
        Some(wgpu::RenderPassTimestampWrites { query_set: &q.set, beginning_of_pass_write_index: None, end_of_pass_write_index: Some(1) })
    }

    /// Once every pass is recorded.
    pub fn finish(&mut self, encoder: &mut wgpu::CommandEncoder, triangles: u64, draws: u32) {
        (self.last.triangles, self.last.draws) = (triangles, draws);
        if let Some(q) = &mut self.queries {
            if let Some(slot) = q.now.take().map(|k| &q.slots[k]) {
                encoder.resolve_query_set(&q.set, 0..2, &q.resolved, 0);
                encoder.copy_buffer_to_buffer(&q.resolved, 0, &slot.buffer, 0, BYTES);
                slot.state.store(WRITTEN, Ordering::Release);
            }
        }
        self.stop();
    }

    /// Takes the time since `start` as the frame's; called again after the submit, it covers that too.
    pub fn stop(&mut self) {
        if let Some(c) = &self.clock {
            self.last.cpu_ms = (c.seconds() * 1e3) as f32;
        }
    }

    pub fn timings(&self) -> FrameTimings {
        self.last
    }
}
