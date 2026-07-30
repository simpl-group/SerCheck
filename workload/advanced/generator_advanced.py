import json
import os
import random
import shutil
from typing import Dict, List, Tuple

try:
    from workload.generator_base import AtomicCounter, BaseWorkloadGenerator
    from workload import stmt_templates
    from workload.constants import DEFAULT_TABLE_SUFFIX
except ModuleNotFoundError:
    import sys

    sys.path.append(os.path.join(os.path.dirname(__file__), "../.."))
    from workload.generator_base import AtomicCounter, BaseWorkloadGenerator
    from workload import stmt_templates
    from workload.constants import DEFAULT_TABLE_SUFFIX


SQL_STRING_TYPE = "VARCHAR(32)"
SCHEMA_STRING_TYPE = "String"

SEGMENTS = ["retail", "business", "vip", "trial"]
ORDER_STATUSES = ["open", "paid", "shipped", "held"]
PAYMENT_METHODS = ["card", "wire", "cash", "credit"]
REGIONS = [1, 2, 3, 4]

CUSTOMER_SEED_ROWS = [
    (1, "retail", 1, 120),
    (2, "business", 2, 240),
    (3, "vip", 1, 360),
    (4, "trial", 3, 60),
]
ORDER_SEED_ROWS = [
    (101, 1, 500, "open"),
    (102, 1, 700, "paid"),
    (103, 2, 300, "shipped"),
    (104, 5, 900, "held"),
]
PAYMENT_SEED_ROWS = [
    (1001, 101, 250, "card"),
    (1002, 102, 700, "wire"),
    (1003, 105, 125, "cash"),
]

CUSTOMER_ID_START = min(row[0] for row in CUSTOMER_SEED_ROWS)
NEXT_CUSTOMER_ID = max(row[0] for row in CUSTOMER_SEED_ROWS) + 1
ORDER_ID_START = min(row[0] for row in ORDER_SEED_ROWS)
NEXT_ORDER_ID = max(row[0] for row in ORDER_SEED_ROWS) + 1
NEXT_PAYMENT_ID = max(row[0] for row in PAYMENT_SEED_ROWS) + 1


def _sql_string(value: str) -> str:
    escaped = value.replace("'", "''")
    return f"'{escaped}'"


class AdvancedWorkloadGenerator(BaseWorkloadGenerator):
    """Multi-table workload with joins and projected SELECT statements."""

    def __init__(self, *, table_suffix: str = DEFAULT_TABLE_SUFFIX, **kwargs):
        super().__init__(table_suffix=table_suffix, **kwargs)
        if self.use_extra:
            raise ValueError("advanced workload generator does not support use_extra")

        self.customers_table = f"iso_customers{table_suffix}"
        self.orders_table = f"iso_orders{table_suffix}"
        self.payments_table = f"iso_payments{table_suffix}"
        self.table_names = [
            self.customers_table,
            self.orders_table,
            self.payments_table,
        ]
        self.customer_id_counter = AtomicCounter(NEXT_CUSTOMER_ID)
        self.order_id_counter = AtomicCounter(NEXT_ORDER_ID)
        self.payment_id_counter = AtomicCounter(NEXT_PAYMENT_ID)

    def _create_table_sql_statements(self) -> List[str]:
        int_type = stmt_templates.SQL_INT64_TYPE
        return [
            f"""
            CREATE TABLE {self.customers_table} (
                id {int_type} PRIMARY KEY,
                segment {SQL_STRING_TYPE},
                region {int_type},
                score {int_type}
            );
            """,
            f"""
            CREATE TABLE {self.orders_table} (
                id {int_type} PRIMARY KEY,
                customer_id {int_type},
                amount {int_type},
                status {SQL_STRING_TYPE}
            );
            """,
            f"""
            CREATE TABLE {self.payments_table} (
                id {int_type} PRIMARY KEY,
                order_id {int_type},
                amount {int_type},
                method {SQL_STRING_TYPE}
            );
            """,
        ]

    def _seed_insert_sql_statements(self) -> List[str]:
        customer_values = ", ".join(
            f"({row_id}, {_sql_string(segment)}, {region}, {score})"
            for row_id, segment, region, score in CUSTOMER_SEED_ROWS
        )
        order_values = ", ".join(
            f"({row_id}, {customer_id}, {amount}, {_sql_string(status)})"
            for row_id, customer_id, amount, status in ORDER_SEED_ROWS
        )
        payment_values = ", ".join(
            f"({row_id}, {order_id}, {amount}, {_sql_string(method)})"
            for row_id, order_id, amount, method in PAYMENT_SEED_ROWS
        )
        return [
            (
                f"INSERT INTO {self.customers_table} "
                "(id, segment, region, score) VALUES "
                f"{customer_values}"
            ),
            (
                f"INSERT INTO {self.orders_table} "
                "(id, customer_id, amount, status) VALUES "
                f"{order_values}"
            ),
            (
                f"INSERT INTO {self.payments_table} "
                "(id, order_id, amount, method) VALUES "
                f"{payment_values}"
            ),
        ]

    def init_environment(self):
        if os.path.exists(self.log_dir):
            shutil.rmtree(self.log_dir)
        os.makedirs(self.log_dir, exist_ok=True)

        conn = self._connect()
        cursor = None
        try:
            cursor = conn.cursor()
            for table_name in reversed(self.table_names):
                cursor.execute(f"DROP TABLE IF EXISTS {table_name};")
            for stmt in self._create_table_sql_statements():
                cursor.execute(stmt)
            for stmt in self._seed_insert_sql_statements():
                cursor.execute(stmt)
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
            for table_name in reversed(self.table_names):
                cursor.execute(f"DROP TABLE IF EXISTS {table_name};")
            conn.commit()
        finally:
            if cursor is not None:
                cursor.close()
            conn.close()

    def write_schema_into_file(self):
        int_type = stmt_templates.SCHEMA_INT_TYPE
        schema_info = {
            self.customers_table: {
                "columns": [
                    {"name": "id", "type": int_type},
                    {"name": "segment", "type": SCHEMA_STRING_TYPE},
                    {"name": "region", "type": int_type},
                    {"name": "score", "type": int_type},
                ],
                "row_id_columns": ["id"],
            },
            self.orders_table: {
                "columns": [
                    {"name": "id", "type": int_type},
                    {"name": "customer_id", "type": int_type},
                    {"name": "amount", "type": int_type},
                    {"name": "status", "type": SCHEMA_STRING_TYPE},
                ],
                "row_id_columns": ["id"],
            },
            self.payments_table: {
                "columns": [
                    {"name": "id", "type": int_type},
                    {"name": "order_id", "type": int_type},
                    {"name": "amount", "type": int_type},
                    {"name": "method", "type": SCHEMA_STRING_TYPE},
                ],
                "row_id_columns": ["id"],
            },
        }
        output_path = os.path.join(self.log_dir, "schema.json")
        with open(output_path, "w") as f:
            f.write(json.dumps(schema_info, indent=2))

    def write_db_into_file(self, filename_prefix: str):
        conn = self._connect()
        cursor = None
        rows_by_table = {}
        try:
            cursor = self._create_dict_cursor(conn)
            for table_name in self.table_names:
                cursor.execute(f"SELECT * FROM {table_name} ORDER BY id;")
                rows_by_table[table_name] = [dict(row) for row in cursor.fetchall()]
        finally:
            if cursor is not None:
                cursor.close()
            conn.close()

        output_path = os.path.join(self.log_dir, f"{filename_prefix}.json")
        with open(output_path, "w") as f:
            f.write(json.dumps(rows_by_table, indent=2))

    def _sample_small_value(self) -> int:
        return random.randint(0, 1000)

    def _sample_region(self) -> int:
        return random.choice(REGIONS)

    def _sample_id_from_current_range(self, first_id: int, counter: AtomicCounter) -> int:
        return random.randint(first_id, counter.current() - 1)

    def _sample_customer_id(self) -> int:
        return self._sample_id_from_current_range(
            CUSTOMER_ID_START,
            self.customer_id_counter,
        )

    def _sample_order_id(self) -> int:
        return self._sample_id_from_current_range(
            ORDER_ID_START,
            self.order_id_counter,
        )

    def _insert_customer_stmt(self) -> Tuple[str, int, None]:
        rid = self.customer_id_counter.next()
        segment = random.choice(SEGMENTS)
        region = self._sample_region()
        score = self._sample_small_value()
        stmt = (
            f"INSERT INTO {self.customers_table} "
            "(id, segment, region, score) VALUES "
            f"({rid}, {_sql_string(segment)}, {region}, {score})"
        )
        return stmt, rid, None

    def _insert_order_stmt(self) -> Tuple[str, int, None]:
        rid = self.order_id_counter.next()
        customer_id = self._sample_customer_id()
        amount = self._sample_small_value()
        status = random.choice(ORDER_STATUSES)
        stmt = (
            f"INSERT INTO {self.orders_table} "
            "(id, customer_id, amount, status) VALUES "
            f"({rid}, {customer_id}, {amount}, {_sql_string(status)})"
        )
        return stmt, rid, None

    def _insert_payment_stmt(self) -> Tuple[str, int, None]:
        rid = self.payment_id_counter.next()
        order_id = self._sample_order_id()
        amount = self._sample_small_value()
        method = random.choice(PAYMENT_METHODS)
        stmt = (
            f"INSERT INTO {self.payments_table} "
            "(id, order_id, amount, method) VALUES "
            f"({rid}, {order_id}, {amount}, {_sql_string(method)})"
        )
        return stmt, rid, None

    def _insert_stmt(self):
        return random.choice(
            [
                self._insert_customer_stmt,
                self._insert_order_stmt,
                self._insert_payment_stmt,
            ]
        )()

    def _update_stmt(self, *_unused):
        return random.choice(
            [
                (
                    f"UPDATE {self.customers_table} "
                    "SET score = score + 25 "
                    f"WHERE segment = 'vip' AND region = {self._sample_region()}"
                ),
                (
                    f"UPDATE {self.customers_table} "
                    "SET segment = 'business' "
                    "WHERE segment = 'trial' AND score < 100"
                ),
                (
                    f"UPDATE {self.orders_table} "
                    "SET status = 'paid' "
                    "WHERE status = 'open' AND amount >= 500"
                ),
                (
                    f"UPDATE {self.orders_table} "
                    "SET amount = amount + 50 "
                    f"WHERE status = 'shipped' "
                    f"AND customer_id = {self._sample_customer_id()}"
                ),
                (
                    f"UPDATE {self.payments_table} "
                    "SET method = 'credit' "
                    "WHERE method = 'cash' OR method = 'wire'"
                ),
                (
                    f"UPDATE {self.payments_table} "
                    "SET amount = amount + 10 "
                    f"WHERE method = 'card' AND order_id = {self._sample_order_id()}"
                ),
            ]
        ), None

    def _delete_stmt(self, *_unused):
        return random.choice(
            [
                (
                    f"DELETE FROM {self.customers_table} "
                    "WHERE segment = 'trial' AND score < 100"
                ),
                (
                    f"DELETE FROM {self.orders_table} "
                    f"WHERE status = 'held' "
                    f"AND customer_id = {self._sample_customer_id()}"
                ),
                (
                    f"DELETE FROM {self.orders_table} "
                    "WHERE status = 'open' AND amount < 100"
                ),
                (
                    f"DELETE FROM {self.payments_table} "
                    f"WHERE method = 'cash' AND order_id = {self._sample_order_id()}"
                ),
                (
                    f"DELETE FROM {self.payments_table} "
                    "WHERE amount = 0 OR method = 'credit'"
                ),
            ]
        ), None

    def _select_stmt(self, *_unused):
        c = self.customers_table
        o = self.orders_table
        p = self.payments_table
        region = self._sample_region()
        other_region = self._sample_region()
        return random.choice(
            [
                (
                    f"SELECT o.id AS order_id, o.customer_id AS customer_id, "
                    f"o.amount AS order_amount, o.status AS order_status "
                    f"FROM {o} o "
                    "WHERE o.status = 'open' OR o.status = 'paid'"
                ),
                (
                    f"SELECT c.id AS customer_id, c.segment AS segment, "
                    f"o.id AS order_id, o.amount AS order_amount "
                    f"FROM {c} c JOIN {o} o ON c.id = o.customer_id "
                    "WHERE c.segment = 'business' OR c.segment = 'vip'"
                ),
                (
                    f"SELECT c.id AS customer_id, c.region AS region, "
                    f"o.id AS order_id, o.status AS order_status "
                    f"FROM {c} c LEFT JOIN {o} o ON c.id = o.customer_id "
                    f"WHERE c.region = {region} OR c.region = {other_region}"
                ),
                (
                    f"SELECT c.id AS customer_id, p.id AS payment_id, "
                    f"p.method AS payment_method "
                    f"FROM {c} c CROSS JOIN {p} p "
                    f"WHERE c.region = {self._sample_region()} AND p.method = 'card'"
                ),
                (
                    f"SELECT c.id AS customer_id, o.id AS order_id, "
                    f"p.id AS payment_id, p.amount AS payment_amount "
                    f"FROM {c} c JOIN {o} o ON c.id = o.customer_id "
                    f"LEFT JOIN {p} p ON o.id = p.order_id "
                    "WHERE o.status = 'paid' OR p.method = 'card'"
                ),
                (
                    f"SELECT c.segment AS segment, o.status AS order_status, "
                    f"p.method AS payment_method "
                    f"FROM {c} c JOIN {o} o ON c.id = o.customer_id "
                    f"JOIN {p} p ON o.id = p.order_id "
                    "WHERE c.score >= 100 AND p.amount > 0"
                ),
            ]
        )

    def _build_ops_from_choices(self, choices: List[str], *_unused) -> List[Dict]:
        plan = []
        for op in choices:
            if op == "insert":
                stmt, rid, write_id = self._insert_stmt()
                entry = {"op": op, "stmt": stmt, "inserted_id": rid}
                if write_id is not None:
                    entry["write_id"] = write_id
                plan.append(entry)
            elif op == "update":
                stmt, write_id = self._update_stmt()
                entry = {"op": op, "stmt": stmt}
                if write_id is not None:
                    entry["write_id"] = write_id
                plan.append(entry)
            elif op == "delete":
                stmt, write_id = self._delete_stmt()
                entry = {"op": op, "stmt": stmt}
                if write_id is not None:
                    entry["write_id"] = write_id
                plan.append(entry)
            else:
                plan.append({"op": op, "stmt": self._select_stmt()})
        return plan

    def _generate_global_ops(self) -> Dict[int, List[List[Dict]]]:
        return {
            session_id: [
                self._build_ops_from_choices(self._random_op_choices())
                for _ in range(self.txs_per_session)
            ]
            for session_id in range(1, self.num_session + 1)
        }
