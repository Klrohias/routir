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
        Err(DbErr::Custom("不能删除历史价格与结算记录".into()))
    }
}

const SCHEMA: &str = r#"
ALTER TABLE model_prices ADD COLUMN extras jsonb NOT NULL DEFAULT '{}', ADD COLUMN revision uuid NOT NULL DEFAULT gen_random_uuid();
CREATE TABLE price_versions(revision uuid PRIMARY KEY, model text NOT NULL, snapshot jsonb NOT NULL, recorded_at timestamptz NOT NULL DEFAULT clock_timestamp());
CREATE INDEX price_history ON price_versions(model,recorded_at DESC);
CREATE TABLE price_sync_batches(id uuid PRIMARY KEY DEFAULT gen_random_uuid(),created_at timestamptz NOT NULL DEFAULT now(),
 changes jsonb NOT NULL,rolled_back_at timestamptz);
INSERT INTO price_versions SELECT revision,model,to_jsonb(mp),updated_at FROM model_prices mp;
CREATE FUNCTION version_price() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 NEW.revision:=gen_random_uuid(); NEW.updated_at:=clock_timestamp(); NEW.extras:=coalesce(NEW.extras,'{}');
 RETURN NEW;
END $$;
CREATE TRIGGER price_revision BEFORE INSERT OR UPDATE ON model_prices FOR EACH ROW EXECUTE FUNCTION version_price();
CREATE FUNCTION record_price() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 INSERT INTO price_versions(revision,model,snapshot) VALUES(NEW.revision,NEW.model,to_jsonb(NEW));
 RETURN NEW;
END $$;
CREATE TRIGGER price_record AFTER INSERT OR UPDATE ON model_prices FOR EACH ROW EXECUTE FUNCTION record_price();
ALTER TABLE usage_logs ADD COLUMN price_revision uuid REFERENCES price_versions,
 ADD COLUMN extras jsonb NOT NULL DEFAULT '{}', ADD COLUMN tool_calls jsonb NOT NULL DEFAULT '{}',
 ADD COLUMN tool_cost numeric(26,10) NOT NULL DEFAULT 0, ADD COLUMN cache_written bigint NOT NULL DEFAULT 0,
 ADD COLUMN cache_written_1h bigint NOT NULL DEFAULT 0, ADD COLUMN image_variant text;

CREATE TABLE tool_defaults(singleton boolean PRIMARY KEY CHECK(singleton), prices jsonb NOT NULL);
INSERT INTO tool_defaults VALUES(true,'{"web_search":10,"file_search":2.5,"google_search":14}');
CREATE FUNCTION effective_extras(extra jsonb) RETURNS jsonb LANGUAGE sql STABLE AS $$
 SELECT jsonb_set(extra,'{tools}',
   (CASE WHEN (extra->'tools'->>'google_search')::numeric > 0 THEN prices - 'google_search_grounded_prompt'
         WHEN (extra->'tools'->>'google_search_grounded_prompt')::numeric > 0 THEN prices - 'google_search'
         ELSE prices END) || coalesce(extra->'tools','{}'))
 FROM tool_defaults
$$;

CREATE FUNCTION tool_fee(rules jsonb, calls jsonb) RETURNS numeric LANGUAGE sql IMMUTABLE AS $$
 SELECT coalesce(sum((rules->'tools'->>key)::numeric * value::numeric),0)/1000 FROM jsonb_each_text(calls)
$$;

CREATE FUNCTION image_fee(rules jsonb, variant text, base numeric) RETURNS numeric LANGUAGE sql IMMUTABLE AS $$
 SELECT coalesce((rules->'images'->>variant)::numeric,
     (rules->'images'->>(split_part(variant,':',1)||':*'))::numeric,
     (rules->'images'->>('*:'||split_part(variant,':',2)))::numeric,base)
$$;

DROP FUNCTION reserve_request;
CREATE FUNCTION reserve_request(owner_id uuid,pid uuid,kid uuid,cid uuid,upstream uuid,requested text,
 canonical text,routed text,endpoint text,estimated_in bigint,estimated_out bigint,images bigint,actor uuid,rule text,quote numeric,
 variant text DEFAULT 'auto:auto',tools jsonb DEFAULT '{}') RETURNS uuid LANGUAGE plpgsql AS $$
DECLARE
 pricing model_prices%ROWTYPE; rate numeric; hold numeric; request_id uuid:=gen_random_uuid(); started timestamptz;
BEGIN
 PERFORM 1 FROM users WHERE id=owner_id AND NOT suspended FOR UPDATE;
 IF NOT FOUND THEN RETURN NULL; END IF;
 SELECT c.multiplier INTO rate FROM projects p JOIN channels c ON c.id=p.channel_id JOIN api_keys k ON k.project_id=p.id
 WHERE p.id=pid AND p.enabled AND p.user_id=owner_id AND c.id=cid AND c.enabled AND k.id=kid AND k.enabled
 AND key_creator_active(pid,k.created_by) AND (k.expires_at IS NULL OR k.expires_at>clock_timestamp())
 AND (k.allowed_models='[]' OR k.allowed_models ? canonical)
 AND (k.allowed_protocols='[]' OR k.allowed_protocols ? replace(endpoint,'.ws',''))
 AND coalesce(p.aliases->>requested,requested)=canonical
 AND (actor IS NULL OR actor=owner_id OR EXISTS(SELECT 1 FROM project_members WHERE project_id=pid AND user_id=actor AND role='developer'))
 FOR SHARE OF p,k;
 IF NOT FOUND THEN RETURN NULL; END IF;
 SELECT * INTO pricing FROM model_prices WHERE model=canonical;
 IF NOT FOUND OR pricing.expression IS DISTINCT FROM rule THEN RETURN NULL; END IF;
 pricing.extras:=effective_extras(pricing.extras);
 IF rule IS NOT NULL THEN
   IF quote IS NULL OR quote<0 THEN RETURN NULL; END IF;
   hold:=quote;
 ELSE
   pricing.per_image:=CASE WHEN endpoint LIKE 'images/%' THEN image_fee(pricing.extras,variant,pricing.per_image) END;
   hold:=coalesce(pricing.per_image*images,
     (pricing.input_price*estimated_in+pricing.output_price*estimated_out)*tier_rate(pricing.tiers,estimated_in)/1000000);
 END IF;
 hold:=round(rate*(hold+tool_fee(pricing.extras,tools)),10);
 IF hold=0 AND coalesce(pricing.per_image,pricing.input_price+pricing.output_price+
    coalesce(pricing.cached_price,0)+coalesce(pricing.image_input_price,0))>0 THEN hold:=0.0000000001; END IF;
 started:=clock_timestamp();
 IF hold>available_credit(owner_id,pid,kid,started,request_id) THEN RETURN NULL; END IF;
 INSERT INTO usage_logs(id,user_id,project_id,api_key_id,channel_id,upstream_id,model,billable_model,routed_model,protocol,
 input_price,output_price,image_input_price,per_image,cached_price,tiers,multiplier,input_tokens,reserved,created_at,heartbeat,actor_id,expression,
 price_revision,extras,image_variant)
 VALUES(request_id,owner_id,pid,kid,cid,upstream,requested,canonical,routed,endpoint,
 pricing.input_price,pricing.output_price,pricing.image_input_price,pricing.per_image,pricing.cached_price,
 pricing.tiers,rate,estimated_in,hold,started,started,actor,rule,pricing.revision,pricing.extras,variant);
 UPDATE api_keys SET last_used_at=started WHERE id=kid;
 RETURN request_id;
END $$;

DROP FUNCTION settle_request;
CREATE FUNCTION settle_request(rid uuid,final_status text,tin bigint,tout bigint,approx boolean,
 charge boolean,images bigint,pixels bigint,hits bigint,http_code integer,quote numeric,tier text,
 calls jsonb DEFAULT '{}',writes bigint DEFAULT 0,long_writes bigint DEFAULT 0)
RETURNS void LANGUAGE plpgsql AS $$
DECLARE
 item usage_logs%ROWTYPE; amount numeric; paid numeric; factor numeric; fee numeric; write_price numeric;
BEGIN
 PERFORM 1 FROM users WHERE id=(SELECT user_id FROM usage_logs WHERE id=rid) FOR UPDATE;
 SELECT * INTO item FROM usage_logs WHERE id=rid AND finished_at IS NULL FOR UPDATE;
 IF NOT FOUND THEN RETURN; END IF;
 IF final_status='expired' THEN
   IF item.heartbeat>clock_timestamp()-interval '15 minutes' THEN RETURN; END IF;
   tin:=item.input_tokens; tout:=item.output_tokens;
 END IF;
 factor:=CASE WHEN item.expression IS NOT NULL OR item.per_image IS NOT NULL THEN 1 ELSE tier_rate(item.tiers,tin) END;
 hits:=least(tin,hits); writes:=least(writes,tin-hits); long_writes:=least(long_writes,writes);
 pixels:=least(pixels,tin-hits-writes);
 IF item.expression IS NOT NULL AND charge AND (quote IS NULL OR quote<0) THEN
    final_status:='error'; charge:=false;
 END IF;
 write_price:=coalesce((item.extras->>'write')::numeric,item.input_price);
 fee:=CASE WHEN charge THEN round(item.multiplier*tool_fee(item.extras,calls),10) ELSE 0 END;
 amount:=fee+CASE WHEN charge AND item.expression IS NOT NULL THEN round(item.multiplier*quote,10)
 WHEN charge THEN round(item.multiplier*coalesce(item.per_image*images,
 (item.input_price*(tin-pixels-hits-writes)+coalesce(item.image_input_price,item.input_price)*pixels+
 write_price*(writes-long_writes)+coalesce((item.extras->>'write_1h')::numeric,write_price)*long_writes+
 coalesce(item.cached_price,item.input_price)*hits+item.output_price*tout)*factor/1000000),10) ELSE 0 END;
 paid:=least(amount,available_credit(item.user_id,item.project_id,item.api_key_id,item.created_at,rid));
 UPDATE usage_logs SET status=final_status,input_tokens=tin,output_tokens=tout,cached_tokens=hits,
 tool_calls=calls,tool_cost=fee,cache_written=writes,cache_written_1h=long_writes,
 image_count=images,image_tokens=pixels,estimated=approx,finished_at=clock_timestamp(),
 first_token_ms=coalesce(first_token_ms,CASE WHEN tout>0 THEN round(extract(epoch FROM clock_timestamp()-created_at)*1000)::bigint END),
 cost=paid,shortfall=amount-paid,matched_tier=tier,tier_factor=factor,http_status=http_code WHERE id=rid;
 UPDATE users SET balance=balance-paid WHERE id=item.user_id;
END $$;
"#;
