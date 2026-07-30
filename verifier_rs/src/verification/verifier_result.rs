#[derive(Clone, Debug)]
pub struct VerifierResult {
    pub satisfiable: bool,
    pub tx_order: Option<Vec<usize>>,
}
