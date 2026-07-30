import json
import os
import random
import shutil
import threading
import time
from abc import ABC, abstractmethod
from decimal import Decimal, ROUND_FLOOR, ROUND_HALF_UP
from typing import Any, Dict, Iterator, List, Optional

try:
    from workload import stmt_templates
    from workload.constants import (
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
        OP_CHOICES,
    )
except ModuleNotFoundError:
    import sys

    sys.path.append(os.path.join(os.path.dirname(__file__), ".."))
    from workload import stmt_templates
    from workload.constants import (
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
        OP_CHOICES,
    )


class AtomicCounter:
    def __init__(self, start: int = 1):
        self._value = start
        self._lock = threading.Lock()

    def next(self) -> int:
        with self._lock:
            value = self._value
            self._value += 1
            return value

    def current(self) -> int:
        with self._lock:
            return self._value


class BaseWorkloadGenerator(ABC):
    db_name = "Database"
    db_error_type = Exception
    returning_columns = stmt_templates.EXTRA_RETURNING_COLUMNS

    def __init__(
        self,
        *,
        ops_per_tx: int = DEFAULT_OPS_PER_TX,
        txs_per_session: int = DEFAULT_TXS_PER_SESSION,
        num_session: int = DEFAULT_NUM_SESSION,
        log_dir: str = DEFAULT_LOG_DIR,
        use_extra: bool = DEFAULT_USE_EXTRA,
        read_percentage: float = DEFAULT_READ_PERCENTAGE,
        overlap_percentage: float = DEFAULT_OVERLAP_PERCENTAGE,
        db_max_retries: int = DEFAULT_DB_MAX_RETRIES,
        db_retry_backoff: float = DEFAULT_DB_RETRY_BACKOFF,
        db_retry_backoff_cap: float = DEFAULT_DB_RETRY_BACKOFF_CAP,
        table_suffix: str = DEFAULT_TABLE_SUFFIX,
        db_config: Optional[Dict[str, Any]] = None,
    ):
        self.ops_per_tx = ops_per_tx
        self.txs_per_session = txs_per_session
        self.num_session = num_session
        self.log_dir = log_dir
        self.use_extra = use_extra
        if read_percentage < 0 or read_percentage > 100:
            raise ValueError("read_percentage must be between 0 and 100")
        self.read_percentage = read_percentage
        if overlap_percentage < 0 or overlap_percentage > 100:
            raise ValueError("overlap_percentage must be between 0 and 100")
        self.overlap_percentage = overlap_percentage
        if db_max_retries < 0:
            raise ValueError("db_max_retries must be >= 0")
        if db_retry_backoff < 0:
            raise ValueError("db_retry_backoff must be >= 0")
        if db_retry_backoff_cap < 0:
            raise ValueError("db_retry_backoff_cap must be >= 0")
        self.db_max_retries = db_max_retries
        self.db_retry_backoff = db_retry_backoff
        self.db_retry_backoff_cap = db_retry_backoff_cap
        self.db_config = db_config or self.load_default_db_config()
        self.id_counter = AtomicCounter()
        self.write_id_counter = AtomicCounter()
        self.table_name = f"iso{table_suffix}"

    def _sample_value(self) -> int:
        return random.randint(0, stmt_templates.MAX_INT64 - 1)

    def _overlap_predicate_count(self, predicate_count: int) -> int:
        raw_count = (
            Decimal(predicate_count)
            * Decimal(str(self.overlap_percentage))
            / Decimal(100)
        )
        rounded = int(raw_count.to_integral_value(rounding=ROUND_HALF_UP))
        return max(0, min(predicate_count, rounded))

    def _overlap_boundary(self) -> int:
        return self._scale_by_overlap(stmt_templates.MAX_INT64)

    def _scale_by_overlap(self, value: int) -> int:
        boundary = (
            Decimal(value)
            * Decimal(str(self.overlap_percentage))
            / Decimal(100)
        )
        return int(boundary.to_integral_value(rounding=ROUND_FLOOR))

    def _predicate_ranges(self, predicate_count: int) -> list[tuple[int, int]]:
        if predicate_count <= 0:
            return []

        overlap_count = self._overlap_predicate_count(predicate_count)
        disjoint_count = predicate_count - overlap_count
        overlap_boundary = self._overlap_boundary()
        ranges = []

        for idx in range(overlap_count):
            start = idx
            end = overlap_boundary - idx
            ranges.append((start, max(start + 1, end)))

        remaining_length = stmt_templates.MAX_INT64 - overlap_boundary
        for idx in range(disjoint_count):
            start = overlap_boundary + remaining_length * idx // disjoint_count
            end = overlap_boundary + remaining_length * (idx + 1) // disjoint_count
            ranges.append((start, max(start + 1, end)))

        return ranges

    @abstractmethod
    def load_default_db_config(self) -> Dict[str, Any]:
        raise NotImplementedError

    @abstractmethod
    def _connect(self):
        raise NotImplementedError

    @abstractmethod
    def _create_dict_cursor(self, conn):
        raise NotImplementedError

    @abstractmethod
    def _begin_transaction(self, conn, cursor) -> None:
        raise NotImplementedError

    def _commit_transaction(self, conn, cursor) -> None:
        conn.commit()

    def _rollback_transaction(self, conn, cursor) -> None:
        conn.rollback()

    @abstractmethod
    def _cursor_has_rows(self, cursor) -> bool:
        raise NotImplementedError

    @abstractmethod
    def _is_retryable_error(self, exc: Exception) -> bool:
        raise NotImplementedError

    @abstractmethod
    def _format_db_error(self, exc: Exception) -> str:
        raise NotImplementedError

    def _with_returning(self, stmt: str) -> str:
        return stmt

    def _sleep_retry_backoff(self, attempt: int) -> None:
        base = self.db_retry_backoff * (2**attempt)
        capped = min(base, self.db_retry_backoff_cap)
        jitter = random.uniform(0, capped)
        time.sleep(capped + jitter)

    def _create_table_sql(self) -> str:
        return stmt_templates.create_table_sql(self.table_name, self.use_extra)

    def _seed_insert_sql(self) -> str:
        rows = [(self.id_counter.next(), self._sample_value()) for _ in range(10)]
        if self.use_extra:
            write_id = self.write_id_counter.next()
            return stmt_templates.seed_insert_sql(
                self.table_name,
                rows,
                write_id=write_id,
            )
        return stmt_templates.seed_insert_sql(self.table_name, rows)

    def init_environment(self):
        if os.path.exists(self.log_dir):
            shutil.rmtree(self.log_dir)
        os.makedirs(self.log_dir, exist_ok=True)

        conn = self._connect()
        cursor = None
        try:
            cursor = conn.cursor()
            cursor.execute(f"DROP TABLE IF EXISTS {self.table_name};")
            cursor.execute(self._create_table_sql())
            cursor.execute(self._seed_insert_sql())
            conn.commit()
        finally:
            if cursor is not None:
                cursor.close()
            conn.close()

    def finalize_environment(self):
        conn = self._connect()
        cursor = None
        try:
            cursor = conn.cursor()
            cursor.execute(f"DROP TABLE IF EXISTS {self.table_name};")
            conn.commit()
        finally:
            if cursor is not None:
                cursor.close()
            conn.close()

    def write_schema_into_file(self):
        columns = stmt_templates.schema_columns(self.use_extra)

        schema_info = {self.table_name: {
            "columns": columns,
            "row_id_columns": ["id"]
        }}
        output_path = os.path.join(self.log_dir, f"schema.json")
        with open(output_path, "w") as f:
            f.write(json.dumps(schema_info, indent=2))

    def write_db_into_file(self, filename_prefix: str):
        conn = self._connect()
        cursor = None
        try:
            cursor = self._create_dict_cursor(conn)
            cursor.execute(f"SELECT * FROM {self.table_name};")
            rows = cursor.fetchall()
        finally:
            if cursor is not None:
                cursor.close()
            conn.close()

        output_path = os.path.join(self.log_dir, f"{filename_prefix}.json")
        with open(output_path, "w") as f:
            f.write(json.dumps({self.table_name: rows}, indent=2))

    def _insert_stmt(self):
        rid = self.id_counter.next()
        val = self._sample_value()
        if self.use_extra:
            write_id = self.write_id_counter.next()
            template = stmt_templates.insert_stmt(
                self.table_name,
                row_id=rid,
                val=val,
                write_id=write_id,
            )
            return self._with_returning(template), rid, write_id
        template = stmt_templates.insert_stmt(self.table_name, row_id=rid, val=val)
        return template, rid, None

    def _update_stmt(self, predicate_range: tuple[int, int]):
        val = self._sample_value()
        min_val, max_val = predicate_range
        if self.use_extra:
            write_id = self.write_id_counter.next()
            template = stmt_templates.update_stmt_template(
                self.table_name,
                val=val,
                min_val=min_val,
                max_val=max_val,
                write_id=write_id,
            )
            return self._with_returning(template), write_id
        template = stmt_templates.update_stmt_template(
            self.table_name,
            val=val,
            min_val=min_val,
            max_val=max_val,
        )
        return template, None

    def _delete_stmt(self, predicate_range: tuple[int, int]):
        min_val, max_val = predicate_range
        template = stmt_templates.delete_stmt_template(
            self.table_name,
            min_val=min_val,
            max_val=max_val,
        )
        if self.use_extra:
            write_id = self.write_id_counter.next()
            return self._with_returning(template), write_id
        return template, None

    def _select_stmt(self, predicate_range: tuple[int, int]):
        min_val, max_val = predicate_range
        return stmt_templates.select_stmt_template(
            self.table_name,
            min_val=min_val,
            max_val=max_val,
        )

    def _op_weights(self) -> List[float]:
        write_weights = [1, 2, 1]
        write_percentage = 100.0 - self.read_percentage
        total_write_weight = sum(write_weights)
        scaled_write_weights = [
            weight * write_percentage / total_write_weight for weight in write_weights
        ]
        return [*scaled_write_weights, self.read_percentage]

    def _random_op_choices(self) -> List[str]:
        return random.choices(OP_CHOICES, weights=self._op_weights(), k=self.ops_per_tx)

    def _build_ops_from_choices(
        self,
        choices: List[str],
        predicate_ranges: Iterator[tuple[int, int]],
    ) -> List[Dict]:
        plan = []
        for op in choices:
            if op == "insert":
                stmt, rid, write_id = self._insert_stmt()
                entry = {"op": op, "stmt": stmt, "inserted_id": rid}
                if write_id is not None:
                    entry["write_id"] = write_id
                plan.append(entry)
            elif op == "update":
                stmt, write_id = self._update_stmt(next(predicate_ranges))
                entry = {"op": op, "stmt": stmt}
                if write_id is not None:
                    entry["write_id"] = write_id
                plan.append(entry)
            elif op == "delete":
                stmt, write_id = self._delete_stmt(next(predicate_ranges))
                entry = {"op": op, "stmt": stmt}
                if write_id is not None:
                    entry["write_id"] = write_id
                plan.append(entry)
            else:
                stmt = self._select_stmt(next(predicate_ranges))
                plan.append({"op": op, "stmt": stmt})
        return plan

    def _generate_global_ops(self) -> Dict[int, List[List[Dict]]]:
        choices_by_session = {
            session_id: [
                self._random_op_choices()
                for _ in range(self.txs_per_session)
            ]
            for session_id in range(1, self.num_session + 1)
        }
        predicate_count = sum(
            1
            for tx_choices in choices_by_session.values()
            for choices in tx_choices
            for op in choices
            if op != "insert"
        )
        predicate_range_pool = self._predicate_ranges(predicate_count)
        random.shuffle(predicate_range_pool)
        predicate_ranges = iter(predicate_range_pool)
        return {
            session_id: [
                self._build_ops_from_choices(choices, predicate_ranges)
                for choices in tx_choices
            ]
            for session_id, tx_choices in choices_by_session.items()
        }

    def execute_transaction(
        self,
        session_id: int,
        ops: List[Dict],
        *,
        conn=None,
        cursor=None,
    ) -> Dict:
        if conn is None or cursor is None:
            raise ValueError("execute_transaction requires an existing connection and cursor")
        tx_log = {"obs": [], "success": None, "session_id": session_id}
        start_time = time.perf_counter()
        db_error_type = self.db_error_type
        try:
            for attempt in range(self.db_max_retries + 1):
                try:
                    self._begin_transaction(conn, cursor)
                    for op in ops:
                        stmt = op["stmt"]
                        cursor.execute(stmt)
                        rows = cursor.fetchall() if self._cursor_has_rows(cursor) else []
                        entry = {"op": op["op"], "stmt": stmt, "query_result": rows, "start_time": time.perf_counter()}
                        if op["op"] in ("update", "delete", "insert"):
                            entry["affected_rows"] = cursor.rowcount
                        if "inserted_id" in op:
                            entry["inserted_id"] = op["inserted_id"]
                        if "write_id" in op:
                            entry["write_id"] = op["write_id"]
                        tx_log["obs"].append(entry)
                    self._commit_transaction(conn, cursor)
                    tx_log["success"] = True
                    return tx_log
                except db_error_type as exc:
                    self._rollback_transaction(conn, cursor)
                    if attempt < self.db_max_retries and self._is_retryable_error(exc):
                        # print("[workload] retryable error encountered, will retry transaction.")
                        self._sleep_retry_backoff(attempt)
                        tx_log["obs"] = []
                        continue
                    tx_log["success"] = False
                    tx_log["error"] = self._format_db_error(exc)
                    print(f"{self.db_name} error in transaction:", exc)
                    print("[workload] all attempts exhausted, aborting transaction.")
                    return tx_log
        except Exception as exc:
            self._rollback_transaction(conn, cursor)
            tx_log["success"] = False
            tx_log["error"] = str(exc)
            print("App error in transaction:", exc)
            return tx_log
        finally:
            tx_log["duration"] = time.perf_counter() - start_time

    def _session_worker(self, session_id: int, tx_plans: List[List[Dict]]):
        session_path = os.path.join(self.log_dir, f"session_{session_id}.log")
        tx_logs = []
        db_error_type = self.db_error_type
        try:
            conn = self._connect()
        except db_error_type as exc:
            print(f"[workload] session {session_id} failed to connect: {exc}")
            raise

        cursor = None
        try:
            cursor = self._create_dict_cursor(conn)
            for ops in tx_plans:
                tx_logs.append(
                    self.execute_transaction(
                        session_id,
                        ops,
                        conn=conn,
                        cursor=cursor,
                    )
                )
                # sleep to reduce possible conflicts
                time.sleep(random.uniform(0.01, 0.1))
            with open(session_path, "w") as f:
                f.write(json.dumps(tx_logs, indent=2))
        finally:
            if cursor is not None:
                cursor.close()
            conn.close()

    def run_sessions(self):
        if self.num_session <= 0:
            return
        tx_plans_by_session = self._generate_global_ops()
        threads = []
        for session_id in range(1, self.num_session + 1):
            thread = threading.Thread(
                target=self._session_worker,
                args=(session_id, tx_plans_by_session[session_id]),
            )
            threads.append(thread)
            thread.start()

        for thread in threads:
            thread.join()

        history = []
        for session_id in range(1, self.num_session + 1):
            session_path = os.path.join(self.log_dir, f"session_{session_id}.log")
            with open(session_path, "r") as f:
                history.extend(json.load(f))
            os.remove(session_path)

        history_path = os.path.join(self.log_dir, "history.log")
        with open(history_path, "w") as f:
            f.write(f"{json.dumps(history, indent=2)}\n")

    def run_random_sessions(self):
        self.run_sessions()
