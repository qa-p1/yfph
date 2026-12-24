//! One model file, ready to be asked.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use rten::{Model, NodeId, RunOptions, ThreadPool, Value, ValueOrView};
use rten_tensor::prelude::*;
use rten_tensor::Tensor;

/// Half of the processor at most, so games and calls keep the rest.
fn threads() -> Arc<ThreadPool> {
    static POOL: OnceLock<Arc<ThreadPool>> = OnceLock::new();
    Arc::clone(POOL.get_or_init(|| {
        let all = std::thread::available_parallelism().map_or(2, |n| n.get());
        Arc::new(ThreadPool::with_num_threads((all / 2).clamp(1, 4)))
    }))
}

pub struct Net {
    model: Model,
    input: NodeId,
    outputs: Vec<NodeId>,
    name: String,
}

impl Net {
    pub fn open(dir: &Path, name: &str) -> Result<Self, String> {
        let bytes = std::fs::read(dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
        let model = Model::load(bytes).map_err(|e| format!("{name}: {e}"))?;
        let input = *model
            .input_ids()
            .first()
            .ok_or_else(|| format!("{name}: no input"))?;
        Ok(Self {
            input,
            outputs: model.output_ids().to_vec(),
            model,
            name: name.to_owned(),
        })
    }

    /// Asks the model. The answers are in the model's own order.
    pub fn run(&self, shape: &[usize], data: Vec<f32>) -> Option<Vec<Vec<f32>>> {
        if shape.iter().product::<usize>() != data.len() {
            return None;
        }
        let input = Tensor::from_data(shape, data);
        let opts = RunOptions::default().with_thread_pool(Some(threads()));
        let got = self.model.run(
            vec![(self.input, ValueOrView::from(input.view()))],
            &self.outputs,
            Some(opts),
        );
        match got {
            Ok(v) => v
                .into_iter()
                .map(|v| match v {
                    Value::FloatTensor(t) => Some(t.to_vec()),
                    _ => None,
                })
                .collect(),
            Err(e) => {
                log::warn!("{}: {e}", self.name);
                None
            }
        }
    }
}
