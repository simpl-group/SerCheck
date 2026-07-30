use anyhow::Result;
use history_converter::history_adapter::parse_elle_history_text;
use serde_json::json;

#[test]
fn skips_non_ok_lines_before_full_edn_parsing() -> Result<()> {
    let parsed = parse_elle_history_text(
        "\
{:type :info, :f :start-partition, :value [:isolated {\"n2\" #{\"n1\"}}], :time 1, :process :nemesis, :shard \"config\", :index 0}
{:type :ok, :f :txn, :value [[:append 7 1] [:r 7 [1]]], :time 2, :process 3, :index 1}
",
    )?;

    assert_eq!(parsed.stats.session_count, 1);
    assert_eq!(parsed.stats.transaction_count, 1);
    assert_eq!(parsed.stats.event_count, 2);
    assert_eq!(
        parsed.workload.history_json,
        json!([
            {
                "obs": [
                    {
                        "op": "update",
                        "stmt": "UPDATE kv SET v = 1 WHERE id = 7",
                        "query_result": [],
                        "affected_rows": 1
                    },
                    {
                        "op": "select",
                        "stmt": "SELECT * FROM kv WHERE id = 7",
                        "query_result": [
                            { "id": 7, "v": 1 }
                        ],
                        "query_result_elle": [
                            { "id": 7, "v": [1] }
                        ]
                    }
                ],
                "success": true,
                "session_id": 3
            }
        ])
    );
    Ok(())
}
