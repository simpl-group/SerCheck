BASE_RETURNING_COLUMNS = "id, val"
EXTRA_RETURNING_COLUMNS = "id, val, write_id_curr, write_id_last"

MAX_INT64 = 2**63 - 1
SQL_INT64_TYPE = "BIGINT"
SCHEMA_INT_TYPE = "Int"


def schema_columns(use_extra: bool) -> list[dict[str, str]]:
    columns = [
        {"name": "id", "type": SCHEMA_INT_TYPE},
        {"name": "val", "type": SCHEMA_INT_TYPE},
    ]
    if use_extra:
        columns.extend(
            [
                {"name": "write_id_curr", "type": SCHEMA_INT_TYPE},
                {"name": "write_id_last", "type": SCHEMA_INT_TYPE},
            ]
        )
    return columns


def create_table_sql(table_name: str, use_extra: bool) -> str:
    columns = [
        f"id {SQL_INT64_TYPE} PRIMARY KEY",
        f"val {SQL_INT64_TYPE}",
    ]
    if use_extra:
        columns.extend(
            [
                f"write_id_curr {SQL_INT64_TYPE}",
                f"write_id_last {SQL_INT64_TYPE}",
            ]
        )
    column_sql = ",\n                ".join(columns)
    return f"""
            CREATE TABLE {table_name} (
                {column_sql}
            );
            """


def seed_insert_sql(
    table_name: str,
    rows: list[tuple[int, int]],
    *,
    write_id: int | None = None,
) -> str:
    if write_id is not None:
        values_str = ", ".join(
            f"({row_id}, {val}, {write_id}, -1)" for row_id, val in rows
        )
        return (
            f"INSERT INTO {table_name} "
            "(id, val, write_id_curr, write_id_last) VALUES "
            f"{values_str}"
        )

    values_str = ", ".join(f"({row_id}, {val})" for row_id, val in rows)
    return f"INSERT INTO {table_name} (id, val) VALUES {values_str}"


def insert_stmt(
    table_name: str,
    *,
    row_id: int,
    val: int,
    write_id: int | None = None,
) -> str:
    if write_id is not None:
        return (
            f"INSERT INTO {table_name} (id, val, write_id_curr, write_id_last) "
            f"VALUES ({row_id}, {val}, {write_id}, -1)"
        )
    return f"INSERT INTO {table_name} (id, val) VALUES ({row_id}, {val})"


def update_stmt_template(
    table_name: str,
    *,
    val: int,
    min_val: int,
    max_val: int,
    write_id: int | None = None,
) -> str:
    if write_id is not None:
        extra_assignments = (
            f", write_id_curr = {write_id}, write_id_last = write_id_curr"
        )
    else:
        extra_assignments = ""

    return (
        f"UPDATE {table_name} SET val = {val}{extra_assignments} "
        f"WHERE {min_val} <= val AND val < {max_val}"
    )


def delete_stmt_template(
    table_name: str,
    *,
    min_val: int,
    max_val: int,
) -> str:
    return f"DELETE FROM {table_name} WHERE {min_val} <= val AND val < {max_val}"


def select_stmt_template(
    table_name: str,
    *,
    min_val: int,
    max_val: int,
) -> str:
    return f"SELECT * FROM {table_name} WHERE {min_val} <= val AND val < {max_val}"
