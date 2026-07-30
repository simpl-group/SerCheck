import os
import sys

try:
    from workload.advanced.generator_advanced import AdvancedWorkloadGenerator
    from workload.generator_pg import (
        DEFAULT_DB_MAX_RETRIES,
        DEFAULT_DB_RETRY_BACKOFF,
        DEFAULT_DB_RETRY_BACKOFF_CAP,
        DEFAULT_LOG_DIR,
        DEFAULT_NUM_SESSION,
        DEFAULT_OPS_PER_TX,
        DEFAULT_OVERLAP_PERCENTAGE,
        DEFAULT_READ_PERCENTAGE,
        DEFAULT_TABLE_SUFFIX,
        DEFAULT_TXS_PER_SESSION,
        DEFAULT_USE_EXTRA,
        WorkloadGenerator as PostgresWorkloadGenerator,
    )
except ModuleNotFoundError:
    sys.path.append(os.path.join(os.path.dirname(__file__), "../.."))
    from workload.advanced.generator_advanced import AdvancedWorkloadGenerator
    from workload.generator_pg import (
        DEFAULT_DB_MAX_RETRIES,
        DEFAULT_DB_RETRY_BACKOFF,
        DEFAULT_DB_RETRY_BACKOFF_CAP,
        DEFAULT_LOG_DIR,
        DEFAULT_NUM_SESSION,
        DEFAULT_OPS_PER_TX,
        DEFAULT_OVERLAP_PERCENTAGE,
        DEFAULT_READ_PERCENTAGE,
        DEFAULT_TABLE_SUFFIX,
        DEFAULT_TXS_PER_SESSION,
        DEFAULT_USE_EXTRA,
        WorkloadGenerator as PostgresWorkloadGenerator,
    )

__all__ = [
    "DEFAULT_DB_MAX_RETRIES",
    "DEFAULT_DB_RETRY_BACKOFF",
    "DEFAULT_DB_RETRY_BACKOFF_CAP",
    "DEFAULT_LOG_DIR",
    "DEFAULT_NUM_SESSION",
    "DEFAULT_OPS_PER_TX",
    "DEFAULT_OVERLAP_PERCENTAGE",
    "DEFAULT_READ_PERCENTAGE",
    "DEFAULT_TABLE_SUFFIX",
    "DEFAULT_TXS_PER_SESSION",
    "DEFAULT_USE_EXTRA",
    "WorkloadGenerator",
]


class WorkloadGenerator(AdvancedWorkloadGenerator, PostgresWorkloadGenerator):
    db_name = "Postgres advanced"
