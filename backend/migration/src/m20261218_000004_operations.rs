use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(SCHEMA).await?;
        Ok(())
    }

    async fn down(&self, _: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Custom(
            "资金账本不可直接移除，请使用迁移前备份".into(),
        ))
    }
}

const SCHEMA: &str = r#"
CREATE TABLE operations_config (
 singleton boolean PRIMARY KEY DEFAULT true CHECK(singleton),
 config jsonb NOT NULL DEFAULT '{"failures":0,"cooldown":60,"retries":0,"low_balance":0,"budget_percent":0,"upstream_alerts":false,"email":false,"alert_minutes":60,"proxies":[],"reserve_factor":1,"default_output":1024,"image_tokens":4096}'
);
INSERT INTO operations_config DEFAULT VALUES;
CREATE TABLE traffic_rules (
 scope text NOT NULL CHECK(scope IN ('user','project','key','upstream')),
 target uuid NOT NULL, rpm bigint NOT NULL, tpm bigint NOT NULL, concurrency bigint NOT NULL,
 daily numeric(26,10) NOT NULL, networks cidr[] NOT NULL, PRIMARY KEY(scope,target)
);
ALTER TABLE api_keys ADD COLUMN networks cidr[] NOT NULL DEFAULT '{}', ADD COLUMN daily numeric(26,10);
ALTER TABLE channels ADD COLUMN archived_at timestamptz, ADD COLUMN removed boolean NOT NULL DEFAULT false;
ALTER TABLE upstreams ADD COLUMN archived_at timestamptz, ADD COLUMN removed boolean NOT NULL DEFAULT false;
CREATE TABLE archived_prices(model text PRIMARY KEY, snapshot jsonb NOT NULL, archived_at timestamptz DEFAULT now());
CREATE TABLE purchase_prices (
 upstream_id uuid REFERENCES upstreams, model text, input numeric(20,8) NOT NULL,
 output numeric(20,8) NOT NULL, cached numeric(20,8), image numeric(20,8), per_image numeric(20,8),
 PRIMARY KEY(upstream_id,model)
);
CREATE TABLE circuits (
 upstream_id uuid REFERENCES upstreams, model text, failures int NOT NULL DEFAULT 0,
 retry_at timestamptz, trial uuid, PRIMARY KEY(upstream_id,model)
);
CREATE TABLE notices (
 id uuid PRIMARY KEY DEFAULT gen_random_uuid(), user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
 category text NOT NULL, subject text NOT NULL, message text NOT NULL, created_at timestamptz DEFAULT clock_timestamp(),
 read_at timestamptz, delivery text, next_try timestamptz, attempts int NOT NULL DEFAULT 0
);
CREATE INDEX notices_recent ON notices(user_id,category,subject,created_at DESC);
CREATE INDEX notices_delivery ON notices(next_try) WHERE delivery='pending';
CREATE INDEX notices_unread ON notices(user_id) WHERE read_at IS NULL;
CREATE TABLE audit_events (
 id uuid PRIMARY KEY DEFAULT gen_random_uuid(), actor uuid NOT NULL, username text NOT NULL,
 method text NOT NULL, path text NOT NULL, target text, status int, created_at timestamptz DEFAULT clock_timestamp()
);
CREATE INDEX audit_recent ON audit_events(created_at DESC);
ALTER TABLE usage_logs ADD COLUMN purchase jsonb, ADD COLUMN supplier_cost numeric,
 ADD COLUMN expected_tokens bigint DEFAULT 0, ADD COLUMN review text, ADD COLUMN reviewer uuid,
 ADD COLUMN attempts jsonb NOT NULL DEFAULT '[]';
CREATE INDEX upstream_traffic ON usage_logs(upstream_id,created_at DESC);
CREATE INDEX active_upstream ON usage_logs(upstream_id) WHERE finished_at IS NULL;
CREATE INDEX usage_recent ON usage_logs(created_at DESC);
CREATE TABLE money_events (
 seq bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, id uuid UNIQUE NOT NULL DEFAULT gen_random_uuid(),
 user_id uuid NOT NULL, kind text NOT NULL, reference uuid NOT NULL, actor uuid, reason text,
 amount numeric(26,10) NOT NULL DEFAULT 0, frozen numeric(26,10) NOT NULL DEFAULT 0,
 balance_after numeric(26,10) NOT NULL, frozen_after numeric(26,10) NOT NULL,
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(), UNIQUE(kind,reference)
);
CREATE INDEX wallet_history ON money_events(user_id,seq DESC);
CREATE INDEX wallet_reference ON money_events(reference);
CREATE FUNCTION post_event(owner_id uuid, event_type text, ref uuid, delta numeric, held numeric,
 operator_id uuid DEFAULT NULL, note text DEFAULT NULL) RETURNS void LANGUAGE plpgsql AS $$
DECLARE prev money_events%ROWTYPE;
BEGIN
 PERFORM 1 FROM users WHERE id=owner_id FOR UPDATE;
 SELECT * INTO prev FROM money_events WHERE user_id=owner_id ORDER BY seq DESC LIMIT 1;
 INSERT INTO money_events(user_id,kind,reference,amount,frozen,balance_after,frozen_after,actor,reason)
 VALUES(owner_id,event_type,ref,delta,held,coalesce(prev.balance_after,0)+delta,coalesce(prev.frozen_after,0)+held,operator_id,note);
END $$;
LOCK TABLE users,usage_logs,redeem_codes,balance_adjustments IN SHARE ROW EXCLUSIVE MODE;
INSERT INTO money_events(user_id,kind,reference,amount,balance_after,frozen_after)
 SELECT id,'opening',id,balance,balance,0 FROM users;
SELECT post_event(user_id,'hold',id,0,reserved) FROM usage_logs WHERE finished_at IS NULL;
CREATE VIEW reconciliation AS
 SELECT u.id,u.username,u.balance,coalesce(t.total,0) AS recorded,coalesce(t.held,0) AS recorded_frozen,
 coalesce(l.active,0) AS frozen, u.balance-coalesce(t.total,0) AS difference,coalesce(l.active,0)-coalesce(t.held,0) AS frozen_difference
 FROM users u LEFT JOIN (SELECT user_id,sum(amount) total,sum(frozen) held FROM money_events GROUP BY user_id)t ON t.user_id=u.id
 LEFT JOIN (SELECT user_id,sum(reserved) active FROM usage_logs WHERE finished_at IS NULL GROUP BY user_id)l ON l.user_id=u.id;
CREATE FUNCTION record_credit() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 IF TG_TABLE_NAME='redeem_codes' THEN PERFORM post_event(NEW.redeemed_by,'redeem',NEW.id,NEW.amount,0);
 ELSE PERFORM post_event(NEW.user_id,'adjust',NEW.id,NEW.amount,0,NEW.admin_id); END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER credited AFTER UPDATE OF redeemed_by ON redeem_codes FOR EACH ROW WHEN (OLD.redeemed_by IS NULL AND NEW.redeemed_by IS NOT NULL) EXECUTE FUNCTION record_credit();
CREATE TRIGGER adjusted AFTER INSERT ON balance_adjustments FOR EACH ROW EXECUTE FUNCTION record_credit();

CREATE FUNCTION emit_notice(uid uuid, category_name text, source_id text, body text) RETURNS void LANGUAGE plpgsql AS $$
DECLARE opts jsonb;
BEGIN
 SELECT config INTO opts FROM operations_config;
 INSERT INTO notices(user_id,category,subject,message,delivery,next_try)
 SELECT id,category_name,source_id,body,CASE WHEN (opts->>'email')::boolean THEN 'pending' END,now()
 FROM users u WHERE NOT suspended AND (id=uid OR (uid IS NULL AND role='admin')) AND NOT EXISTS(
 SELECT 1 FROM notices n WHERE n.user_id=u.id AND n.category=category_name AND n.subject=source_id
 AND n.created_at>now()-make_interval(mins=>(opts->>'alert_minutes')::int));
END $$;
CREATE FUNCTION notify_balance() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE cutoff numeric;
BEGIN
 SELECT (config->>'low_balance')::numeric INTO cutoff FROM operations_config;
 IF cutoff>0 AND NEW.balance<=cutoff AND NEW.balance<OLD.balance THEN
 PERFORM emit_notice(NEW.id,'balance',NEW.id::text,'账户总余额降至 $'||NEW.balance||'，请及时充值。'); END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER low_funds AFTER UPDATE OF balance ON users FOR EACH ROW EXECUTE FUNCTION notify_balance();

CREATE FUNCTION observe_route(uid uuid, label text, ok boolean, rid uuid) RETURNS void LANGUAGE plpgsql AS $$
DECLARE opts jsonb; threshold int; state circuits%ROWTYPE; title text;
BEGIN
 SELECT config INTO opts FROM operations_config;
 threshold:=(opts->>'failures')::int;
 IF threshold=0 AND NOT (opts->>'upstream_alerts')::boolean THEN RETURN; END IF;
 INSERT INTO circuits(upstream_id,model) VALUES(uid,label) ON CONFLICT DO NOTHING;
 SELECT * INTO state FROM circuits WHERE upstream_id=uid AND model=label FOR UPDATE;
 IF state.retry_at IS NOT NULL AND rid IS NOT NULL AND state.trial IS DISTINCT FROM rid THEN RETURN; END IF;
 IF ok THEN
   IF state.retry_at IS NOT NULL THEN title:='上游已恢复'; END IF;
   UPDATE circuits SET failures=0,retry_at=NULL,trial=NULL WHERE upstream_id=uid AND model=label;
 ELSE
   state.failures:=state.failures+1;
   IF threshold>0 AND state.failures>=threshold THEN
     state.retry_at:=clock_timestamp()+make_interval(secs=>(opts->>'cooldown')::int);
     title:='上游已熔断';
   ELSIF threshold=0 THEN title:='上游异常'; END IF;
   UPDATE circuits SET failures=state.failures,retry_at=state.retry_at,trial=NULL WHERE upstream_id=uid AND model=label;
 END IF;
 IF title IS NOT NULL AND (opts->>'upstream_alerts')::boolean THEN
   PERFORM emit_notice(NULL,title,uid::text||':'||label,title||' · '||(SELECT name FROM upstreams WHERE id=uid)||' / '||label);
 END IF;
END $$;
CREATE FUNCTION observe_probe() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN PERFORM observe_route(NEW.upstream_id,NEW.model,NEW.success,NULL); RETURN NEW; END $$;
CREATE TRIGGER probe_circuit AFTER INSERT ON probe_results FOR EACH ROW EXECUTE FUNCTION observe_probe();

CREATE FUNCTION snapshot_purchase() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 IF NEW.upstream_id IS NULL THEN RETURN NEW; END IF;
 SELECT to_jsonb(price) INTO NEW.purchase FROM purchase_prices price WHERE upstream_id=NEW.upstream_id AND model=NEW.billable_model;
 RETURN NEW;
END $$;
CREATE TRIGGER purchase_snapshot BEFORE INSERT OR UPDATE OF upstream_id ON usage_logs FOR EACH ROW EXECUTE FUNCTION snapshot_purchase();
CREATE FUNCTION compute_purchase() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE price jsonb:=NEW.purchase;
BEGIN
 IF price IS NOT NULL AND NEW.status IN ('completed','incomplete','interrupted') THEN
 NEW.supplier_cost:=round(CASE WHEN NEW.protocol LIKE 'images/%' AND price->>'per_image' IS NOT NULL
 THEN NEW.image_count*(price->>'per_image')::numeric ELSE
 ((NEW.input_tokens-NEW.cached_tokens-NEW.image_tokens)*(price->>'input')::numeric+
 NEW.cached_tokens*coalesce(price->>'cached',price->>'input')::numeric+
 NEW.image_tokens*coalesce(price->>'image',price->>'input')::numeric+
 NEW.output_tokens*(price->>'output')::numeric)/1000000 END,10); END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER purchase_settled BEFORE UPDATE OF finished_at ON usage_logs FOR EACH ROW WHEN(OLD.finished_at IS NULL AND NEW.finished_at IS NOT NULL) EXECUTE FUNCTION compute_purchase();
CREATE FUNCTION record_usage() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE pct int; project projects%ROWTYPE; spent numeric;
BEGIN
 IF TG_OP='INSERT' THEN
   IF NEW.finished_at IS NOT NULL THEN RETURN NEW; END IF;
   PERFORM post_event(NEW.user_id,'hold',NEW.id,0,NEW.reserved);
 ELSE
   PERFORM post_event(NEW.user_id,'release',NEW.id,0,-NEW.reserved);
   PERFORM post_event(NEW.user_id,'charge',NEW.id,-NEW.cost,0);
   IF NEW.status='completed' OR NEW.status='incomplete' OR (NEW.status='error' AND (NEW.http_status IS NULL OR NEW.http_status>=500 OR NEW.http_status IN (401,403,429))) THEN
     PERFORM observe_route(NEW.upstream_id,NEW.billable_model,NEW.status='completed',NEW.id);
   ELSE UPDATE circuits SET trial=NULL WHERE upstream_id=NEW.upstream_id AND model=NEW.billable_model AND trial=NEW.id; END IF;
 END IF;
 SELECT (config->>'budget_percent')::int INTO pct FROM operations_config;
 IF pct>0 THEN
   SELECT * INTO project FROM projects WHERE id=NEW.project_id;
   IF project.monthly_budget>0 THEN
     SELECT sum(CASE WHEN finished_at IS NULL THEN reserved ELSE cost END) INTO spent FROM usage_logs
       WHERE project_id=project.id AND created_at>=date_trunc('month',now(),'UTC');
     IF spent*100>=project.monthly_budget*pct THEN PERFORM emit_notice(NEW.user_id,'budget',project.id::text,
       '项目「'||project.name||'」本月消费及冻结已达到预算的 '||pct||'% 或以上。'); END IF;
   END IF;
 END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER wallet_hold AFTER INSERT ON usage_logs FOR EACH ROW EXECUTE FUNCTION record_usage();
CREATE TRIGGER wallet_settle AFTER UPDATE OF finished_at ON usage_logs FOR EACH ROW WHEN(OLD.finished_at IS NULL AND NEW.finished_at IS NOT NULL) EXECUTE FUNCTION record_usage();

CREATE FUNCTION key_ip_ok(kid uuid, peer text, forwarded text) RETURNS boolean LANGUAGE sql STABLE AS $$
 WITH client AS (SELECT CASE WHEN EXISTS(SELECT 1 FROM operations_config,jsonb_array_elements_text(config->'proxies') net
 WHERE peer::inet <<= net::inet::cidr) THEN forwarded::inet ELSE peer::inet END ip)
 SELECT (cardinality(k.networks)=0 OR coalesce(ip <<= ANY(k.networks),false)) AND NOT EXISTS(
 SELECT 1 FROM traffic_rules WHERE scope='key' AND target IN(kid,'00000000-0000-0000-0000-000000000000')
 AND cardinality(networks)>0 AND NOT coalesce(ip <<= ANY(networks),false)) FROM api_keys k,client WHERE k.id=kid
$$;
CREATE FUNCTION capacity(kind text, resource uuid, tokens bigint) RETURNS boolean LANGUAGE plpgsql VOLATILE AS $$
DECLARE rates record; stats record; field text;
BEGIN
 SELECT min(nullif(rpm,0)) rpm,min(nullif(tpm,0)) tpm,min(nullif(concurrency,0)) concurrent INTO rates FROM traffic_rules
 WHERE scope=kind AND target IN(resource,'00000000-0000-0000-0000-000000000000');
 IF rates.rpm IS NULL AND rates.tpm IS NULL AND rates.concurrent IS NULL THEN RETURN true; END IF;
 field:=CASE kind WHEN 'user' THEN 'user_id' WHEN 'project' THEN 'project_id' WHEN 'key' THEN 'api_key_id' ELSE 'upstream_id' END;
 EXECUTE format('SELECT count(*) FILTER(WHERE created_at>$2) requests,
 coalesce(sum(CASE WHEN finished_at IS NULL THEN expected_tokens ELSE input_tokens+output_tokens END) FILTER(WHERE created_at>$2),0) volume,
 count(*) FILTER(WHERE finished_at IS NULL) active FROM usage_logs WHERE %I=$1 AND status<>''rejected'' AND (created_at>$2 OR finished_at IS NULL)',field)
 INTO stats USING resource,clock_timestamp()-interval '60 seconds';
 RETURN (rates.rpm IS NULL OR stats.requests<rates.rpm) AND (rates.tpm IS NULL OR stats.volume+tokens<=rates.tpm)
 AND (rates.concurrent IS NULL OR stats.active<rates.concurrent);
END $$;
CREATE FUNCTION claim_route(uid uuid,label text,rid uuid,tokens bigint) RETURNS text LANGUAGE plpgsql AS $$
DECLARE state circuits%ROWTYPE;
BEGIN
 PERFORM 1 FROM upstreams WHERE id=uid AND enabled FOR UPDATE;
 IF NOT FOUND THEN RETURN 'unavailable'; END IF;
 IF NOT capacity('upstream',uid,tokens) THEN RETURN 'limited'; END IF;
 IF (SELECT (config->>'failures')::int FROM operations_config)>0 THEN
 SELECT * INTO state FROM circuits WHERE upstream_id=uid AND model=label FOR UPDATE;
 IF state.retry_at IS NOT NULL THEN
   IF state.retry_at>clock_timestamp() OR state.trial IS NOT NULL THEN RETURN 'unavailable'; END IF;
   UPDATE circuits SET trial=rid WHERE upstream_id=uid AND model=label;
 END IF;
 END IF;
 RETURN 'accepted';
END $$;
ALTER FUNCTION available_credit RENAME TO base_credit;
CREATE FUNCTION available_credit(owner_id uuid,pid uuid,kid uuid,at_time timestamptz,excluding uuid)
RETURNS numeric LANGUAGE sql VOLATILE AS $$
 WITH caps AS (SELECT least(k.daily,(SELECT min(daily) FROM traffic_rules WHERE scope='key' AND daily>0
 AND target IN (kid,'00000000-0000-0000-0000-000000000000'))) AS cap FROM api_keys k WHERE id=kid)
 SELECT greatest(0,least(base_credit(owner_id,pid,kid,at_time,excluding),CASE WHEN cap IS NOT NULL THEN cap-coalesce((
 SELECT sum(CASE WHEN finished_at IS NULL THEN reserved ELSE cost END) FROM usage_logs WHERE api_key_id=kid AND id<>excluding
 AND created_at>=date_trunc('day',at_time,'UTC') AND created_at<date_trunc('day',at_time,'UTC')+interval '24 hours'),0) END)) FROM caps
$$;
"#;
