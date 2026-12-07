# Treasury Spec (BL4605)

**Status:** draft · **Milestone:** M3 · **Engine:** ERP  
**Covers:** SAP Treasury equivalent — bank accounts, statement import (CAMT.053, BAI2, Indian bank CSV), auto-reconciliation rules against AR/AP open items, cash position and 13-week forecast, FX exposure.

---

## 1. Scope and non-goals

This spec defines the **treasury** module for the Sankasi Platform. It manages bank account master data, imports bank statements in standard formats, automatically reconciles statement lines against AR/AP open items, computes real-time cash position, produces a 13-week rolling cash forecast, and tracks FX exposure across foreign-currency bank accounts.

**In scope:** bank account registry, statement import (CAMT.053 XML, BAI2, Indian bank CSV), auto-reconciliation rule engine, cash position dashboard, 13-week cash forecast, FX exposure tracking, integration with ledger posting API.

**Out of scope:** payment execution (handled by AP/purchasing), bank connectivity (SFTP/API adapters are country-pack specific), derivatives/hedging instruments, intercompany netting, in-house banking, cash pooling. These reference treasury tables but have their own specs.

---

## 2. Bank Accounts

### 2.1 Structure

Each tenant maintains a registry of **bank accounts** (`bank_account`). Each account links to a GL cash account in the chart of accounts.

| Column | Type | Notes |
|--------|------|-------|
| `id` | uuid | PK |
| `tenant_id` | uuid | FK → tenant, RLS |
| `name` | text | Human-readable label (e.g. "HDFC Current - INR") |
| `bank_name` | text | Financial institution name |
| `account_number` | text | Account number (masked in API responses) |
| `iban` | text? | IBAN for SEPA/international accounts |
| `swift_bic` | text? | SWIFT/BIC code |
| `currency_code` | text | ISO 4217 currency (e.g. INR, USD, EUR) |
| `gl_account_code` | text | FK → account.code; the cash GL account |
| `branch_code` | text? | IFSC/routing/sort code depending on country |
| `country_code` | text | ISO 3166-1 alpha-2 |
| `status` | enum | `active`, `frozen`, `closed` |
| `last_statement_date` | date? | Most recent imported statement end date |
| `opening_balance` | numeric(20,4) | Balance as of last_statement_date or manual entry |
| `tags` | jsonb | Extensible metadata |
| `created_at` | timestamptz | Immutable after creation |
| `updated_at` | timestamptz | Last modification timestamp |

### 2.2 Validation

- `gl_account_code` must reference an asset-type leaf account in the tenant's chart.
- `currency_code` must match the GL account's currency (or base if null).
- Duplicate `(tenant_id, iban)` or `(tenant_id, bank_name, account_number)` rejected.
- Closed accounts reject new statement imports.

---

## 3. Statement Import

### 3.1 Supported Formats

| Format | Standard | Region | Notes |
|--------|----------|--------|-------|
| CAMT.053 | ISO 20022 XML | Global (EU, IN) | Bank-to-customer statement; supports batched entries |
| BAI2 | ANSI X9.37 | US/Canada | Fixed-width positional format |
| Indian Bank CSV | RBI guideline | India | HDFC/SBI/ICICI/Axis CSV export format |

### 3.2 Import Pipeline

```
raw_file → parse(format) → normalise → deduplicate → persist → reconcile
```

1. **Parse**: format-specific parser extracts statement header (date, opening/closing balance) and line items (date, amount, counterparty, reference, narrative).
2. **Normalise**: convert to canonical `StatementLine` struct with unified field names.
3. **Deduplicate**: skip lines already imported (key: `bank_account_id + statement_date + sequence_number`).
4. **Persist**: insert into `bank_statement_line`; update `bank_account.last_statement_date`.
5. **Reconcile**: trigger auto-reconciliation for newly imported lines.

### 3.3 Statement Line Model

| Column | Type | Notes |
|--------|------|-------|
| `id` | uuid | PK |
| `tenant_id` | uuid | FK → tenant, RLS |
| `bank_account_id` | uuid | FK → bank_account |
| `statement_date` | date | Statement period end date |
| `sequence_number` | int | Position within statement file |
| `value_date` | date | Date funds are available |
| `amount` | numeric(20,4) | Signed: positive = credit/in, negative = debit/out |
| `currency_code` | text | Transaction currency |
| `counterparty_name` | text? | Payee/payor name |
| `counterparty_account` | text? | Counterparty account number/IBAN |
| `reference` | text? | Payment reference / UTR / cheque number |
| `narrative` | text? | Free-text description from bank |
| `transaction_code` | text? | Bank-specific transaction type code |
| `reconciliation_status` | enum | `unmatched`, `auto_matched`, `manual_matched`, `excluded` |
| `matched_document_id` | uuid? | FK → journal_document when reconciled |
| `imported_at` | timestamptz | Import timestamp |

---

## 4. Auto-Reconciliation Rules

### 4.1 Rule Engine

Tenants configure ordered reconciliation rules (`reconciliation_rule`). Each rule is evaluated against unmatched statement lines; first match wins.

| Column | Type | Notes |
|--------|------|-------|
| `id` | uuid | PK |
| `tenant_id` | uuid | FK → tenant, RLS |
| `priority` | int | Lower = evaluated first |
| `name` | text | Human-readable rule name |
| `match_field` | enum | `reference`, `amount_exact`, `amount_tolerance`, `counterparty`, `narrative_contains` |
| `match_operator` | enum | `equals`, `contains`, `starts_with`, `regex`, `within_tolerance` |
| `match_value` | text? | Static value or pattern |
| `tolerance_amount` | numeric(20,4)? | For `within_tolerance` operator |
| `target_doc_type` | enum? | Restrict matches to `invoice`, `payment`, `credit_note`, etc. |
| `auto_post` | bool | If true, create clearing journal entry on match |
| `is_active` | bool | Inactive rules are skipped |
| `created_at` | timestamptz | |
| `updated_at` | timestamptz | |

### 4.2 Matching Logic

For each unmatched statement line, rules are evaluated in priority order:

1. **reference equals**: exact match of `reference` against `journal_document.doc_number` or AR/AP open item reference.
2. **amount_exact**: find single open AR/AP item with matching signed amount.
3. **amount_tolerance**: find open items within ±tolerance_amount.
4. **counterparty equals/contains**: match against party name in AR/AP.
5. **narrative_contains**: substring search in statement narrative against invoice numbers or references.

When exactly one open item matches, the line is marked `auto_matched` and linked to the document. When multiple items match, the line stays `unmatched` for manual review.

### 4.3 Clearing Entry

When `auto_post` is true and a match is found, the system posts a clearing journal entry via the ledger posting API:

- Debit: bank cash account (for receipts) or AP liability account (for payments)
- Credit: AR asset account (for receipts) or bank cash account (for payments)
- Document type: `bank_reconciliation`
- Source ref: `{statement_line_id, matched_document_id}`

---

## 5. Cash Position

### 5.1 Computation

Cash position is computed per tenant as:

```
cash_position(currency) = Σ bank_account.opening_balance
                        + Σ statement_lines(amount) WHERE value_date <= today
                        + Σ unreconciled_credits - Σ unreconciled_debits
```

The position is available per currency and as a base-currency total using current exchange rates.

### 5.2 API

- `GET /api/v1/treasury/cash-position` — returns per-currency and total position
- `GET /api/v1/treasury/cash-position?as_of=2026-12-05` — historical position
- `GET /api/v1/treasury/bank-accounts/{id}/balance` — single account balance

---

## 6. 13-Week Cash Forecast

### 6.1 Data Sources

The forecast aggregates expected inflows and outflows over the next 13 weeks:

| Source | Direction | Confidence |
|--------|-----------|------------|
| AR open items with due dates | Inflow | High (confirmed invoices) |
| AP open items with due dates | Outflow | High (confirmed bills) |
| Recurring payments (payroll, rent) | Outflow | Medium (scheduled) |
| Sales orders not yet invoiced | Inflow | Low (pipeline) |
| Purchase orders not yet billed | Outflow | Low (committed) |
| Manual forecast adjustments | Either | User-defined |

### 6.2 Forecast Row Model

| Column | Type | Notes |
|--------|------|-------|
| `id` | uuid | PK |
| `tenant_id` | uuid | FK → tenant, RLS |
| `week_start` | date | Monday of the forecast week |
| `currency_code` | text | Forecast currency |
| `expected_inflow` | numeric(20,4) | Sum of expected receipts |
| `expected_outflow` | numeric(20,4) | Sum of expected payments |
| `net_flow` | numeric(20,4) | inflow − outflow |
| `cumulative_balance` | numeric(20,4) | Running balance from current position |
| `confidence` | enum | `high`, `medium`, `low` |
| `source_breakdown` | jsonb | Per-source amounts for drill-down |
| `generated_at` | timestamptz | Snapshot timestamp |

### 6.3 Regeneration

Forecast rows are regenerated nightly or on-demand. Previous snapshots are retained for audit. The regeneration job reads AR/AP open items, scheduled payments, and manual adjustments, then projects 13 weekly buckets.

---

## 7. FX Exposure

### 7.1 Tracking

FX exposure arises from bank accounts denominated in non-base currencies. Exposure is computed as:

```
fx_exposure(currency) = bank_account_balance(foreign) × (current_rate − booking_rate)
```

### 7.2 Exposure Summary API

- `GET /api/v1/treasury/fx-exposure` — per-currency unrealised gain/loss
- `GET /api/v1/treasury/fx-exposure?base_currency=INR` — restate in alternate base

### 7.3 Revaluation Integration

Period-end FX revaluation uses the treasury exposure data to generate revaluation journal entries via the ledger's revaluation API. Treasury provides the exposure amounts; ledger posts the entries.

---

## 8. API Surface

### 8.1 Bank Account APIs

- `POST /api/v1/treasury/bank-accounts` — create bank account
- `GET /api/v1/treasury/bank-accounts` — list accounts (filterable by status, currency)
- `GET /api/v1/treasury/bank-accounts/{id}` — get account detail
- `PATCH /api/v1/treasury/bank-accounts/{id}` — update account (name, status, tags)
- `DELETE /api/v1/treasury/bank-accounts/{id}` — soft-close (sets status=closed)

### 8.2 Statement Import APIs

- `POST /api/v1/treasury/statements/import` — upload statement file (multipart)
  ```
  POST /api/v1/treasury/statements/import
  Content-Type: multipart/form-data
  bank_account_id: uuid
  format: camt053 | bai2 | indian_csv
  file: <binary>
  → 201 { imported_lines: 42, duplicates_skipped: 3, auto_matched: 28 }
  ```
- `GET /api/v1/treasury/statements?bank_account={id}&from=2026-11&to=2026-12` — list statement lines
- `GET /api/v1/treasury/statements/unmatched` — lines pending reconciliation

### 8.3 Reconciliation APIs

- `POST /api/v1/treasury/reconciliation/rules` — create rule
- `GET /api/v1/treasury/reconciliation/rules` — list rules (ordered by priority)
- `PUT /api/v1/treasury/reconciliation/rules/{id}` — update rule
- `DELETE /api/v1/treasury/reconciliation/rules/{id}` — delete rule
- `POST /api/v1/treasury/reconciliation/match` — manually match a statement line to a document
- `POST /api/v1/treasury/reconciliation/run` — re-run auto-reconciliation on unmatched lines

### 8.4 Cash Position and Forecast APIs

- `GET /api/v1/treasury/cash-position` — current cash position
- `GET /api/v1/treasury/forecast` — 13-week forecast summary
- `GET /api/v1/treasury/forecast?week_start=2026-12-08` — single week detail
- `POST /api/v1/treasury/forecast/regenerate` — trigger forecast regeneration
- `POST /api/v1/treasury/forecast/adjustments` — add manual adjustment

### 8.5 FX Exposure APIs

- `GET /api/v1/treasury/fx-exposure` — current FX exposure summary
- `POST /api/v1/treasury/fx-exposure/revalue` — trigger period-end revaluation

All APIs respect tenant RLS and user permissions.

---

## 9. Data Model

All tables are tenant-scoped with RLS. Consolidated CREATE TABLE sketches:

```sql
CREATE TABLE bank_account (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES tenant(id),
    name TEXT NOT NULL,
    bank_name TEXT NOT NULL,
    account_number TEXT NOT NULL,
    iban TEXT,
    swift_bic TEXT,
    currency_code TEXT NOT NULL,
    gl_account_code TEXT NOT NULL,
    branch_code TEXT,
    country_code TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','frozen','closed')),
    last_statement_date DATE,
    opening_balance NUMERIC(20,4) NOT NULL DEFAULT 0,
    tags JSONB NOT NULL DEFAULT '{}',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
ALTER TABLE bank_account ENABLE ROW LEVEL SECURITY;
CREATE POLICY bank_account_tenant ON bank_account USING (tenant_id = current_setting('app.tenant_id')::UUID);
CREATE UNIQUE INDEX bank_account_iban_unq ON bank_account(tenant_id, iban) WHERE iban IS NOT NULL;
CREATE UNIQUE INDEX bank_account_number_unq ON bank_account(tenant_id, bank_name, account_number);

CREATE TABLE bank_statement_line (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES tenant(id),
    bank_account_id UUID NOT NULL REFERENCES bank_account(id),
    statement_date DATE NOT NULL,
    sequence_number INT NOT NULL,
    value_date DATE NOT NULL,
    amount NUMERIC(20,4) NOT NULL,
    currency_code TEXT NOT NULL,
    counterparty_name TEXT,
    counterparty_account TEXT,
    reference TEXT,
    narrative TEXT,
    transaction_code TEXT,
    reconciliation_status TEXT NOT NULL DEFAULT 'unmatched'
        CHECK (reconciliation_status IN ('unmatched','auto_matched','manual_matched','excluded')),
    matched_document_id UUID,
    imported_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE(bank_account_id, statement_date, sequence_number)
);
ALTER TABLE bank_statement_line ENABLE ROW LEVEL SECURITY;
CREATE POLICY bsl_tenant ON bank_statement_line USING (tenant_id = current_setting('app.tenant_id')::UUID);
CREATE INDEX bsl_unmatched ON bank_statement_line(tenant_id, reconciliation_status) WHERE reconciliation_status = 'unmatched';

CREATE TABLE reconciliation_rule (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES tenant(id),
    priority INT NOT NULL,
    name TEXT NOT NULL,
    match_field TEXT NOT NULL,
    match_operator TEXT NOT NULL,
    match_value TEXT,
    tolerance_amount NUMERIC(20,4),
    target_doc_type TEXT,
    auto_post BOOLEAN NOT NULL DEFAULT false,
    is_active BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
ALTER TABLE reconciliation_rule ENABLE ROW LEVEL SECURITY;
CREATE POLICY recon_rule_tenant ON reconciliation_rule USING (tenant_id = current_setting('app.tenant_id')::UUID);
CREATE INDEX recon_rule_priority ON reconciliation_rule(tenant_id, priority);

CREATE TABLE cash_forecast_row (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES tenant(id),
    week_start DATE NOT NULL,
    currency_code TEXT NOT NULL,
    expected_inflow NUMERIC(20,4) NOT NULL DEFAULT 0,
    expected_outflow NUMERIC(20,4) NOT NULL DEFAULT 0,
    net_flow NUMERIC(20,4) NOT NULL DEFAULT 0,
    cumulative_balance NUMERIC(20,4) NOT NULL DEFAULT 0,
    confidence TEXT NOT NULL DEFAULT 'medium',
    source_breakdown JSONB NOT NULL DEFAULT '{}',
    generated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE(tenant_id, week_start, currency_code)
);
ALTER TABLE cash_forecast_row ENABLE ROW LEVEL SECURITY;
CREATE POLICY forecast_tenant ON cash_forecast_row USING (tenant_id = current_setting('app.tenant_id')::UUID);

CREATE TABLE forecast_adjustment (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES tenant(id),
    week_start DATE NOT NULL,
    currency_code TEXT NOT NULL,
    amount NUMERIC(20,4) NOT NULL,
    direction TEXT NOT NULL CHECK (direction IN ('inflow','outflow')),
    description TEXT NOT NULL,
    created_by UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
ALTER TABLE forecast_adjustment ENABLE ROW LEVEL SECURITY;
CREATE POLICY adj_tenant ON forecast_adjustment USING (tenant_id = current_setting('app.tenant_id')::UUID);
```

---

## 10. Test Plan

| # | Test case | Type | Expected result |
|---|-----------|------|-----------------|
| T1 | `create_bank_account_validates_gl_account` | Unit | Rejects non-asset or group GL accounts |
| T2 | `duplicate_iban_rejected` | Unit | Second account with same IBAN returns conflict |
| T3 | `import_camt053_parses_correctly` | Unit | Sample CAMT.053 XML produces expected statement lines |
| T4 | `import_bai2_parses_correctly` | Unit | Sample BAI2 file produces expected statement lines |
| T5 | `import_indian_csv_parses_correctly` | Unit | Sample Indian bank CSV produces expected statement lines |
| T6 | `duplicate_statement_lines_skipped` | Unit | Re-importing same file skips existing lines |
| T7 | `auto_reconcile_reference_match` | Integration | Statement line with reference matching AR doc_number is auto-matched |
| T8 | `auto_reconcile_amount_exact_match` | Integration | Single open AP item with exact amount is matched |
| T9 | `auto_reconcile_multiple_matches_stays_unmatched` | Integration | Multiple matching items leaves line unmatched |
| T10 | `auto_reconcile_clearing_entry_posted` | Integration | auto_post=true creates balanced journal entry via ledger |
| T11 | `cash_position_computes_correctly` | Integration | Position equals opening + imported lines up to as-of date |
| T12 | `forecast_generates_13_weeks` | Integration | Regeneration produces exactly 13 weekly rows per currency |
| T13 | `forecast_includes_ar_ap_due_dates` | Integration | AR/AP items appear in correct forecast week |
| T14 | `fx_exposure_calculates_unrealised_gain_loss` | Integration | Non-base account balance × rate delta produces correct exposure |
| T15 | `rls_blocks_cross_tenant_access` | Security | Tenant A cannot read or write tenant B's treasury data |
| T16 | `closed_account_rejects_import` | Integration | Statement import to closed account returns error |

---

## 11. Coverage

This spec satisfies the following backlog rows:

| Row | Feature Area |
|-----|-------------|
| BL4605 | Treasury — bank accounts, statement import, auto-reconciliation, cash position, 13-week forecast, FX exposure |

---

## 12. Migration Path

1. Create tables (`bank_account`, `bank_statement_line`, `reconciliation_rule`, `cash_forecast_row`, `forecast_adjustment`) in a sqlx migration.
2. Add seed reconciliation rules for common patterns (reference match, amount match).
3. Wire statement import endpoint into the server router.
4. Wire auto-reconciliation as a post-import step.
5. Add forecast regeneration to the nightly job scheduler.
6. Country packs provide format-specific parsers for regional bank CSV formats.