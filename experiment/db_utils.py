from __future__ import annotations

from pathlib import Path


def _ensure_project_root_on_path() -> None:
    import sys

    project_root = Path(__file__).resolve().parents[1]
    if str(project_root) not in sys.path:
        sys.path.append(str(project_root))


def _load_postgres_config():
    try:
        from config.pg_db_config import load_db_config  # type: ignore[attr-defined]
        return load_db_config()
    except Exception:
        _ensure_project_root_on_path()
        from config.pg_db_config import load_db_config  # type: ignore[import-not-found]

        return load_db_config()


def _load_mysql_config():
    try:
        from config.mysql_db_config import load_mysql_db_config  # type: ignore[attr-defined]
        return load_mysql_db_config()
    except Exception:
        _ensure_project_root_on_path()
        from config.mysql_db_config import load_mysql_db_config  # type: ignore[import-not-found]

        return load_mysql_db_config()


def get_max_connections(db: str) -> int:
    db = str(db).strip().lower()
    if db in {"mysql", "mariadb"}:
        try:
            import mysql.connector
        except Exception as exc:
            print(f"[workload] Unable to check max_connections: {exc}")
            return 0
        try:
            db_config = _load_mysql_config()
        except Exception as exc:
            print(f"[workload] Unable to import MySQL config: {exc}")
            return 0
        try:
            conn = mysql.connector.connect(**db_config)
            cursor = conn.cursor()
            cursor.execute("SHOW VARIABLES LIKE 'max_connections'")
            row = cursor.fetchone()
            return int(row[1]) if row and row[1] is not None else 0
        except Exception as exc:
            print(f"[workload] Failed to query max_connections: {exc}")
            return 0
        finally:
            try:
                cursor.close()
            except Exception:
                pass
            try:
                conn.close()
            except Exception:
                pass
    try:
        import psycopg2
    except Exception as exc:
        print(f"[workload] Unable to check max_connections: {exc}")
        return 0
    try:
        db_config = _load_postgres_config()
    except Exception as exc:
        print(f"[workload] Unable to import DB config: {exc}")
        return 0
    try:
        conn = psycopg2.connect(**db_config)
        cursor = conn.cursor()
        cursor.execute("SHOW max_connections")
        row = cursor.fetchone()
        return int(row[0]) if row and row[0] is not None else 0
    except Exception as exc:
        print(f"[workload] Failed to query max_connections: {exc}")
        return 0
    finally:
        try:
            cursor.close()
        except Exception:
            pass
        try:
            conn.close()
        except Exception:
            pass
