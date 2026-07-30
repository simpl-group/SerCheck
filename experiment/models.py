from dataclasses import dataclass
from typing import Optional


@dataclass(kw_only=True)
class RunResult:
    num_session: int
    txs_per_session: int
    ops_per_tx: int
    read_percentage: float
    overlap_percentage: float
    use_shared_state: bool
    use_partial_eval: bool
    elapsed_seconds: Optional[float]
    memory_gb: Optional[float]
    success: bool
    success_txs: int
    error: Optional[str] = None
    sat_result: Optional[str] = None
