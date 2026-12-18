use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(UP).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(DOWN).await?;
        Ok(())
    }
}

const UP: &str = r#"
CREATE TABLE settings (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    registration_enabled boolean NOT NULL DEFAULT true,
    verification_enabled boolean NOT NULL DEFAULT false,
    recovery_enabled boolean NOT NULL DEFAULT false,
    code_minutes integer NOT NULL DEFAULT 10 CHECK (code_minutes BETWEEN 1 AND 60),
    site_name varchar(64) NOT NULL DEFAULT 'Routir',
    site_url text NOT NULL DEFAULT '',
    logo_url text NOT NULL DEFAULT '',
    site_description varchar(160) NOT NULL DEFAULT '管理项目与密钥，配置模型路由，实时追踪每笔调用。',
    smtp jsonb,
    log_level text NOT NULL DEFAULT 'info' CHECK (log_level IN ('error','warn','info','debug','trace')),
    CHECK (smtp IS NOT NULL OR NOT (verification_enabled OR recovery_enabled))
);
INSERT INTO settings DEFAULT VALUES;

CREATE TABLE users (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    username varchar(64) UNIQUE NOT NULL,
    email varchar(254) UNIQUE NOT NULL,
    password_hash text NOT NULL,
    role text NOT NULL CHECK (role IN ('user','admin')),
    suspended boolean NOT NULL DEFAULT false,
    balance numeric(26,10) NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE verification_codes (
    email text PRIMARY KEY, digest text NOT NULL,
    attempts int NOT NULL DEFAULT 0,
    sent_at timestamptz NOT NULL DEFAULT now(), expires_at timestamptz NOT NULL
);

CREATE TABLE sessions (
    digest text PRIMARY KEY, user_id uuid NOT NULL REFERENCES users,
    expires_at timestamptz NOT NULL DEFAULT now() + interval '7 days'
);

CREATE TABLE channels (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(), name varchar(128) UNIQUE NOT NULL,
    description text NOT NULL DEFAULT '', multiplier numeric(12,6) NOT NULL CHECK (multiplier > 0),
    enabled boolean NOT NULL DEFAULT true
);

CREATE TABLE upstreams (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(), name varchar(128) NOT NULL,
    channel_id uuid NOT NULL REFERENCES channels, api_base text NOT NULL, api_key text NOT NULL,
    priority integer NOT NULL, weight integer NOT NULL CHECK (weight > 0),
    protocols jsonb NOT NULL, models jsonb NOT NULL, model_mapping jsonb NOT NULL,
    model_protocols jsonb NOT NULL DEFAULT '{}',
    model_capabilities jsonb NOT NULL DEFAULT '{}',
    enabled boolean NOT NULL DEFAULT true
);
CREATE INDEX upstream_routes ON upstreams(channel_id,priority DESC) WHERE enabled;
CREATE TABLE projects (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(), user_id uuid NOT NULL REFERENCES users,
    channel_id uuid NOT NULL REFERENCES channels, name varchar(128) NOT NULL, description text NOT NULL DEFAULT '',
    monthly_budget numeric(26,10) CHECK (monthly_budget >= 0),
    aliases jsonb NOT NULL DEFAULT '{}',
    created_at timestamptz NOT NULL DEFAULT now(), UNIQUE(user_id,name)
);

CREATE TABLE project_members(
    project_id uuid NOT NULL REFERENCES projects ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    role text NOT NULL CHECK(role IN ('viewer','developer')),
    PRIMARY KEY(project_id,user_id)
);

CREATE TABLE api_keys (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(), project_id uuid NOT NULL REFERENCES projects,
    name varchar(128) NOT NULL, key_hash text UNIQUE NOT NULL, key_prefix text NOT NULL,
    spending_limit numeric(26,10) CHECK (spending_limit >= 0),
    expires_at timestamptz,
    allowed_models jsonb NOT NULL DEFAULT '[]',
    allowed_protocols jsonb NOT NULL DEFAULT '[]',
    enabled boolean NOT NULL DEFAULT true, last_used_at timestamptz, created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX project_keys ON api_keys(project_id);

CREATE TABLE redeem_codes (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(), code_hash text UNIQUE NOT NULL, sealed_code text NOT NULL,
    amount numeric(20,8) NOT NULL CHECK (amount > 0), redeemed_by uuid REFERENCES users,
    redeemed_at timestamptz, created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE model_prices (
    model varchar(255) PRIMARY KEY, input_price numeric(20,8) CHECK (input_price >= 0),
    output_price numeric(20,8) CHECK (output_price >= 0),
    image_input_price numeric(20,8) CHECK (image_input_price >= 0),
    per_image numeric(20,8) CHECK (per_image >= 0),
    cached_price numeric(20,8) CHECK (cached_price >= 0),
    tiers jsonb NOT NULL DEFAULT '[]',
    expression text,
    source text NOT NULL, updated_at timestamptz NOT NULL DEFAULT now(),
    CHECK (
        (expression IS NULL AND input_price IS NOT NULL AND output_price IS NOT NULL)
        OR (expression IS NOT NULL AND input_price IS NULL AND output_price IS NULL
            AND image_input_price IS NULL AND cached_price IS NULL AND per_image IS NULL AND tiers = '[]')
    )
);

CREATE TABLE usage_logs (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users,
    actor_id uuid REFERENCES users,
    project_id uuid NOT NULL REFERENCES projects,
    api_key_id uuid NOT NULL REFERENCES api_keys,
    channel_id uuid NOT NULL REFERENCES channels,
    upstream_id uuid REFERENCES upstreams,
    model text NOT NULL,
    billable_model text,
    routed_model text,
    protocol text NOT NULL,
    status text NOT NULL DEFAULT 'waiting',
    http_status int,
    failure text,
    streamed boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    heartbeat timestamptz,
    first_token_ms bigint,
    finished_at timestamptz,

    input_price numeric(20,8),
    output_price numeric(20,8),
    image_input_price numeric(20,8),
    cached_price numeric(20,8),
    per_image numeric(20,8),
    multiplier numeric(12,6),
    tiers jsonb NOT NULL DEFAULT '[]',
    tier_factor numeric NOT NULL DEFAULT 1,
    expression text,
    matched_tier text,

    estimated boolean NOT NULL DEFAULT true,
    input_tokens bigint NOT NULL DEFAULT 0,
    output_tokens bigint NOT NULL DEFAULT 0,
    cached_tokens bigint NOT NULL DEFAULT 0,
    image_tokens bigint NOT NULL DEFAULT 0,
    image_count bigint NOT NULL DEFAULT 0,
    reserved numeric(26,10) NOT NULL DEFAULT 0,
    cost numeric(26,10) NOT NULL DEFAULT 0,
    shortfall numeric(26,10) NOT NULL DEFAULT 0,
    CHECK (status = 'rejected' OR
        (upstream_id IS NOT NULL AND billable_model IS NOT NULL AND routed_model IS NOT NULL
            AND heartbeat IS NOT NULL AND multiplier IS NOT NULL
            AND (expression IS NOT NULL OR (input_price IS NOT NULL AND output_price IS NOT NULL))))
);
CREATE INDEX project_history ON usage_logs(project_id,created_at DESC);
CREATE INDEX active_requests ON usage_logs(project_id) WHERE finished_at IS NULL;
CREATE INDEX monitoring_window ON usage_logs(finished_at) WHERE upstream_id IS NOT NULL;
CREATE INDEX billing_open ON usage_logs(user_id) WHERE finished_at IS NULL;
CREATE INDEX billing_key ON usage_logs(api_key_id);
CREATE INDEX billing_user ON usage_logs(user_id,created_at DESC);

-- Monitoring
CREATE TABLE probe_config (
 singleton boolean PRIMARY KEY DEFAULT true CHECK(singleton),
 enabled boolean NOT NULL DEFAULT false,
 interval_seconds int NOT NULL DEFAULT 300 CHECK(interval_seconds BETWEEN 30 AND 86400),
 timeout_seconds int NOT NULL DEFAULT 20 CHECK(timeout_seconds BETWEEN 1 AND 300)
);
INSERT INTO probe_config DEFAULT VALUES;
CREATE TABLE probe_targets(
 upstream_id uuid NOT NULL REFERENCES upstreams, channel_id uuid NOT NULL REFERENCES channels,
 model text NOT NULL, protocol text NOT NULL, body jsonb NOT NULL,
 next_run timestamptz NOT NULL DEFAULT now(),
 PRIMARY KEY (upstream_id,channel_id,model,protocol)
);
CREATE VIEW probe_routes AS
 SELECT u.id AS upstream_id,u.channel_id,m.model,p.protocol
 FROM upstreams u JOIN channels c ON c.id=u.channel_id
 CROSS JOIN LATERAL jsonb_array_elements_text(u.models) m(model)
 CROSS JOIN LATERAL (
   SELECT jsonb_array_elements_text(coalesce(u.model_protocols->m.model,u.protocols)) AS protocol
   UNION SELECT 'responses.ws' WHERE coalesce(u.model_protocols->m.model,u.protocols) ? 'responses'
 ) p WHERE u.enabled AND c.enabled;

CREATE TABLE probe_results(
 upstream_id uuid NOT NULL, channel_id uuid NOT NULL, model text NOT NULL, protocol text NOT NULL,
 finished_at timestamptz NOT NULL DEFAULT clock_timestamp(), success boolean NOT NULL,
 elapsed bigint NOT NULL, first_ms bigint, tokens bigint, result text NOT NULL
);
CREATE INDEX probe_last ON probe_results(upstream_id,channel_id,model,protocol,finished_at DESC);
CREATE INDEX probe_window ON probe_results(finished_at);

CREATE VIEW monitoring_samples AS
 SELECT channel_id,upstream_id,billable_model AS model,protocol,finished_at,
 'passive'::text AS source,status='completed' AS success,
 round(extract(epoch FROM finished_at-created_at)*1000)::bigint AS elapsed,
 CASE WHEN streamed THEN first_token_ms END AS first_ms,
 CASE WHEN NOT estimated THEN output_tokens END AS tokens,
 coalesce(http_status::text,status) AS result
 FROM usage_logs
 WHERE upstream_id IS NOT NULL AND finished_at IS NOT NULL
 AND status IN ('completed','error','incomplete')
 AND (http_status IS NULL OR http_status NOT IN (400,413,415,422))
 UNION ALL
 SELECT channel_id,upstream_id,model,protocol,finished_at,'active',success,elapsed,first_ms,tokens,result FROM probe_results;

-- Billing
CREATE FUNCTION tier_rate(rules jsonb, tokens bigint) RETURNS numeric LANGUAGE sql IMMUTABLE AS $$
 SELECT coalesce((SELECT (rule->>'factor')::numeric FROM jsonb_array_elements(rules) rule
 WHERE (rule->>'threshold')::bigint <= tokens ORDER BY (rule->>'threshold')::bigint DESC LIMIT 1),1)
$$;

CREATE FUNCTION available_credit(owner_id uuid, pid uuid, kid uuid, at_time timestamptz, excluding uuid)
RETURNS numeric LANGUAGE sql VOLATILE AS $$
 SELECT greatest(0,least(
 u.balance - coalesce((SELECT sum(reserved) FROM usage_logs WHERE user_id=owner_id AND finished_at IS NULL AND id<>excluding),0),
 p.monthly_budget - coalesce((SELECT sum(CASE WHEN finished_at IS NULL THEN reserved ELSE cost END)
 FROM usage_logs WHERE project_id=pid AND id<>excluding
 AND created_at>=date_trunc('month',at_time,'UTC')
 AND created_at< (date_trunc('month',at_time AT TIME ZONE 'UTC')+interval '1 month') AT TIME ZONE 'UTC'),0),
 k.spending_limit - coalesce((SELECT sum(CASE WHEN finished_at IS NULL THEN reserved ELSE cost END)
 FROM usage_logs WHERE api_key_id=kid AND id<>excluding),0)))
 FROM users u JOIN projects p ON p.user_id=u.id JOIN api_keys k ON k.project_id=p.id
 WHERE u.id=owner_id AND p.id=pid AND k.id=kid
$$;

CREATE FUNCTION reserve_request(owner_id uuid,pid uuid,kid uuid,cid uuid,upstream uuid,requested text,
 canonical text,routed text,endpoint text,estimated_in bigint,estimated_out bigint,images bigint,actor uuid,rule text,quote numeric)
RETURNS uuid LANGUAGE plpgsql AS $$
DECLARE
 pricing model_prices%ROWTYPE;
 rate numeric;
 hold numeric;
 request_id uuid:=gen_random_uuid();
 started timestamptz;
BEGIN
 PERFORM 1 FROM users WHERE id=owner_id AND NOT suspended FOR UPDATE;
 IF NOT FOUND THEN RETURN NULL; END IF;
 SELECT c.multiplier INTO rate FROM projects p JOIN channels c ON c.id=p.channel_id JOIN api_keys k ON k.project_id=p.id
 WHERE p.id=pid AND p.user_id=owner_id AND c.id=cid AND c.enabled AND k.id=kid AND k.enabled
 AND (k.expires_at IS NULL OR k.expires_at>clock_timestamp())
 AND (k.allowed_models='[]' OR k.allowed_models ? canonical)
 AND (k.allowed_protocols='[]' OR k.allowed_protocols ? replace(endpoint,'.ws',''))
 AND coalesce(p.aliases->>requested,requested)=canonical
 AND (actor IS NULL OR actor=owner_id OR EXISTS(SELECT 1 FROM project_members WHERE project_id=pid AND user_id=actor AND role='developer'))
 FOR SHARE OF p,k;
 IF NOT FOUND THEN RETURN NULL; END IF;
 SELECT * INTO pricing FROM model_prices WHERE model=canonical;
 IF NOT FOUND OR pricing.expression IS DISTINCT FROM rule THEN RETURN NULL; END IF;
 IF rule IS NOT NULL THEN
   IF quote IS NULL OR quote<0 THEN RETURN NULL; END IF;
   pricing.per_image:=NULL;
   hold:=round(rate*quote,10);
 ELSE
   IF endpoint NOT LIKE 'images/%' THEN pricing.per_image:=NULL; END IF;
   hold:=round(rate*coalesce(pricing.per_image*images,
   (pricing.input_price*estimated_in+pricing.output_price*estimated_out)*tier_rate(pricing.tiers,estimated_in)/1000000),10);
   IF hold=0 AND (coalesce(pricing.per_image,pricing.input_price+pricing.output_price+
       coalesce(pricing.cached_price,0)+coalesce(pricing.image_input_price,0))>0) THEN hold:=0.0000000001; END IF;
 END IF;
 started:=clock_timestamp();
 IF hold>available_credit(owner_id,pid,kid,started,request_id) THEN RETURN NULL; END IF;
 INSERT INTO usage_logs(id,user_id,project_id,api_key_id,channel_id,upstream_id,model,billable_model,routed_model,protocol,
 input_price,output_price,image_input_price,per_image,cached_price,tiers,multiplier,input_tokens,reserved,created_at,heartbeat,actor_id,expression)
 VALUES(request_id,owner_id,pid,kid,cid,upstream,requested,canonical,routed,endpoint,
 pricing.input_price,pricing.output_price,pricing.image_input_price,pricing.per_image,pricing.cached_price,
 pricing.tiers,rate,estimated_in,hold,started,started,actor,rule);
 UPDATE api_keys SET last_used_at=started WHERE id=kid;
 RETURN request_id;
END $$;

CREATE FUNCTION settle_request(rid uuid,final_status text,tin bigint,tout bigint,approx boolean,
 charge boolean,images bigint,pixels bigint,hits bigint,http_code integer,quote numeric,tier text)
RETURNS void LANGUAGE plpgsql AS $$
DECLARE
 item usage_logs%ROWTYPE;
 amount numeric;
 paid numeric;
 factor numeric;
BEGIN
 PERFORM 1 FROM users WHERE id=(SELECT user_id FROM usage_logs WHERE id=rid) FOR UPDATE;
 SELECT * INTO item FROM usage_logs WHERE id=rid AND finished_at IS NULL FOR UPDATE;
 IF NOT FOUND THEN RETURN; END IF;
 IF final_status='expired' THEN
   IF item.heartbeat>clock_timestamp()-interval '15 minutes' THEN RETURN; END IF;
   tin:=item.input_tokens; tout:=item.output_tokens;
 END IF;
 factor:=CASE WHEN item.expression IS NOT NULL THEN 1 WHEN item.per_image IS NULL THEN tier_rate(item.tiers,tin) ELSE 1 END;
 hits:=least(tin,hits);
 pixels:=least(pixels,tin-hits);
 IF item.expression IS NOT NULL AND charge AND (quote IS NULL OR quote<0) THEN
    final_status:='error'; charge:=false;
 END IF;
 amount:=CASE WHEN charge AND item.expression IS NOT NULL THEN round(item.multiplier*quote,10)
 WHEN charge THEN round(item.multiplier*coalesce(item.per_image*images,
 (item.input_price*(tin-pixels-hits)+coalesce(item.image_input_price,item.input_price)*pixels+
 coalesce(item.cached_price,item.input_price)*hits+item.output_price*tout)*factor/1000000),10) ELSE 0 END;
 paid:=least(amount,available_credit(item.user_id,item.project_id,item.api_key_id,item.created_at,rid));
 UPDATE usage_logs SET status=final_status,input_tokens=tin,output_tokens=tout,cached_tokens=hits,
 image_count=images,image_tokens=pixels,estimated=approx,finished_at=clock_timestamp(),
 first_token_ms=coalesce(first_token_ms,CASE WHEN tout>0 THEN round(extract(epoch FROM clock_timestamp()-created_at)*1000)::bigint END),
 cost=paid,shortfall=amount-paid,matched_tier=tier,tier_factor=factor,http_status=http_code WHERE id=rid;
 UPDATE users SET balance=balance-paid WHERE id=item.user_id;
END $$;
"#;

const DOWN: &str = r#"
DROP VIEW monitoring_samples, probe_routes;
DROP FUNCTION settle_request, reserve_request;
DROP FUNCTION available_credit, tier_rate;
DROP TABLE probe_results, probe_targets, probe_config,
    usage_logs, model_prices, redeem_codes, api_keys, project_members,
    projects, upstreams, channels, sessions, verification_codes, users, settings;
"#;
