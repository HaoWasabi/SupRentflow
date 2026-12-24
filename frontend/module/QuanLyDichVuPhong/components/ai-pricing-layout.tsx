"use client"

import { useCallback, useEffect, useMemo, useState } from "react"
import { Sparkles, TrendingUp, CalendarClock, ShieldCheck, AlertTriangle, RefreshCw } from "lucide-react"
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { useLanguageStore } from "@/zustand/language-tranlator"
import { getAiPricingForecast } from "../api/api-ai-pricing"
import type { AiPricingParams, AiPricingResult } from "../types/ai-pricing-types"
import AiLineChart from "./ai-line-chart"
import AiMarketSection from "./ai-market-section"

type FormKey = keyof AiPricingParams

// Chi phí dịch vụ để trống = chưa biết (backend sẽ nhắc nhập để đánh giá lời/lỗ).
const DEFAULTS: Record<FormKey, string> = {
    costElectric: "3000",
    costWater: "15000",
    fixedCostPerRoom: "300000",
    costGrowthPct: "5",
    targetMarginPct: "10",
    maxIncreasePct: "5",
    gapThresholdPct: "10",
    horizon: "12",
    costGarbage: "",
    costWifi: "",
    costCable: "",
    costOther: "",
}

const vnd = (v: number) => new Intl.NumberFormat("vi-VN").format(Math.round(v)) + "đ"
const compact = (v: number) =>
    Math.abs(v) >= 1e6 ? (v / 1e6).toLocaleString("vi-VN", { maximumFractionDigits: 1 }) + " tr"
        : Math.abs(v) >= 1e3 ? (v / 1e3).toLocaleString("vi-VN", { maximumFractionDigits: 1 }) + "k"
            : String(Math.round(v))
const num = (v: number) => v.toLocaleString("vi-VN", { maximumFractionDigits: 1 })
const pctFmt = (v: number) => `${v.toLocaleString("vi-VN", { maximumFractionDigits: 1 })}%`

export default function AiPricingLayout() {
    const { language } = useLanguageStore()
    const vi = language === "vi"
    const t = (v: string, e: string) => (vi ? v : e)

    const [form, setForm] = useState<Record<FormKey, string>>(DEFAULTS)
    const [data, setData] = useState<AiPricingResult | null>(null)
    const [loading, setLoading] = useState(true)
    const [error, setError] = useState<string | null>(null)

    const load = useCallback(async (f: Record<FormKey, string>) => {
        setLoading(true)
        setError(null)
        try {
            const input = Object.fromEntries(
                Object.entries(f).filter(([, v]) => v.trim() !== "").map(([k, v]) => [k, Number(v)])
            ) as Partial<AiPricingParams>
            const res = await getAiPricingForecast(input, language)
            setData(res.data)
        } catch (e) {
            console.error(e)
            setError(t("Không thể tải dự báo AI", "Failed to load AI forecast"))
        } finally {
            setLoading(false)
        }
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [language])

    useEffect(() => {
        load(form)
        // Chỉ tải lần đầu và khi đổi ngôn ngữ; thay đổi tham số cần bấm "Tính lại".
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [language])

    const chart = useMemo(() => {
        if (!data) return null
        const months = Array.from(new Set([...data.history.map((h) => h.month), ...data.forecast.map((f) => f.month)])).sort()
        const hist = new Map(data.history.map((h) => [h.month, h]))
        const fc = new Map(data.forecast.map((f) => [f.month, f]))
        const pick = <T,>(fn: (m: string) => T | null | undefined) => months.map((m) => fn(m) ?? null)
        // Tháng chưa nhập đủ chỉ số không nối vào đường thực tế và không làm điểm bắt đầu dự đoán
        const usable = (m: string, key: "kwhPerRoom" | "m3PerRoom" | "avgRent") =>
            hist.get(m)?.[key] != null && (key === "avgRent" || !hist.get(m)?.incomplete)
        const lastHistWith = (key: "kwhPerRoom" | "m3PerRoom" | "avgRent") => {
            const idx = [...months].reverse().findIndex((m) => usable(m, key))
            return idx === -1 ? -1 : months.length - 1 - idx
        }
        const complete = (key: "kwhPerRoom" | "m3PerRoom") => pick((m) => (usable(m, key) ? hist.get(m)?.[key] : null))
        const partial = (key: "kwhPerRoom" | "m3PerRoom") => pick((m) => (hist.get(m)?.incomplete ? hist.get(m)?.[key] : null))
        // Nối đường dự đoán với điểm thực tế cuối cùng để không bị đứt đoạn
        const bridge = (values: (number | null)[], key: "kwhPerRoom" | "m3PerRoom" | "avgRent") => {
            const i = lastHistWith(key)
            const out = [...values]
            if (i >= 0) out[i] = hist.get(months[i])![key]
            return out
        }
        const milestone = data.recommendation.milestoneMonth
        return {
            months,
            marker: milestone ? months.indexOf(milestone) : null,
            rentHist: pick((m) => hist.get(m)?.avgRent),
            rentPlan: bridge(pick((m) => fc.get(m)?.plannedRent), "avgRent"),
            elecHist: pick((m) => hist.get(m)?.electricPrice),
            waterHist: pick((m) => hist.get(m)?.waterPrice),
            elecNow: pick((m) => (fc.has(m) ? data.current.electricPrice : null)),
            waterNow: pick((m) => (fc.has(m) ? data.current.waterPrice : null)),
            kwhHist: complete("kwhPerRoom"),
            kwhPartial: partial("kwhPerRoom"),
            m3Partial: partial("m3PerRoom"),
            hasPartial: data.history.some((h) => h.incomplete),
            kwhFc: bridge(pick((m) => fc.get(m)?.kwh), "kwhPerRoom"),
            kwhLow: pick((m) => fc.get(m)?.kwhLow),
            kwhHigh: pick((m) => fc.get(m)?.kwhHigh),
            m3Hist: complete("m3PerRoom"),
            m3Fc: bridge(pick((m) => fc.get(m)?.m3), "m3PerRoom"),
            m3Low: pick((m) => fc.get(m)?.m3Low),
            m3High: pick((m) => fc.get(m)?.m3High),
            marginNo: pick((m) => fc.get(m)?.marginPct),
            marginPlan: pick((m) => fc.get(m)?.plannedMarginPct),
            target: pick((m) => (fc.has(m) ? data.assumptions.targetMarginPct : null)),
        }
    }, [data])

    const reasonText = (r: string): string => {
        const map: Record<string, [string, string]> = {
            no_consumption: ["Chưa có chỉ số điện nước để dự đoán.", "No utility readings yet."],
            no_active_contract: ["Chưa có hợp đồng đang hiệu lực.", "No active contracts."],
            margin_above_target: ["Biên lợi nhuận dự kiến luôn cao hơn mục tiêu trong kỳ dự báo.", "Projected margin stays above target for the whole horizon."],
            capped_for_retention: ["Mức cần thiết vượt trần tăng mỗi lần nên được chia thành nhiều đợt để giữ chân khách.", "The needed increase exceeds the per-step cap, so it is split into steps to retain tenants."],
            needs_more_than_two_steps: ["Sau 2 đợt vẫn chưa đạt biên mục tiêu, cần xem lại chi phí cố định hoặc tăng thêm ở đợt sau.", "Two steps still miss the target margin; review fixed costs or plan another step."],
            loss_now: ["Hiện đang lỗ, nên tăng sớm nhất có thể.", "Currently operating at a loss; raise as soon as possible."],
            electric_below_cost: ["Đơn giá điện đang thấp hơn giá vốn. Chỉ nên nâng tới đúng giá vốn, không thu cao hơn giá mua vào.", "Electricity price is below cost. Raise it only up to cost, never above the purchase price."],
            water_below_cost: ["Đơn giá nước đang thấp hơn giá vốn. Chỉ nên nâng tới đúng giá vốn.", "Water price is below cost. Raise it only up to cost."],
            required_above_market: ["Mức giá cần để đạt biên mục tiêu cao hơn giá thị trường ước lượng, nên chỉ đề xuất tăng tới giá thị trường để giữ khách.", "The rent needed for the target margin is above the estimated market price, so the raise stops at market level to retain tenants."],
            breakeven_above_market: ["Giá hòa vốn cao hơn giá thị trường: giữ mức hòa vốn để không lỗ, nhưng có rủi ro mất khách. Nên rà soát chi phí.", "Break-even rent is above market: keeping break-even to avoid losses risks losing tenants. Review costs."],
            hold_for_retention: ["Chưa lỗ và giá đang ngang hoặc cao hơn thị trường, nên giữ giá để giữ khách.", "Not losing money and already at or above market, so hold to retain tenants."],
            below_market: ["Giá đang thấp hơn thị trường từ ngưỡng chênh lệch trở lên: có thể xem xét tăng nhẹ.", "Rent is below market by at least the gap threshold: a small raise can be considered."],
            above_market: ["Giá đang cao hơn thị trường: không nên tăng thêm, cân nhắc giữ hoặc giảm.", "Rent is above market: avoid raising, consider holding or lowering."],
        }
        const m = map[r]
        return m ? t(m[0], m[1]) : r
    }

    const field = (key: keyof AiPricingParams, label: string, hint?: string) => (
        <div className="space-y-1.5">
            <Label htmlFor={`ai-${key}`} className="text-sm font-medium text-gray-700">{label}</Label>
            <Input
                id={`ai-${key}`}
                type="number"
                inputMode="decimal"
                min={0}
                value={form[key]}
                onChange={(e) => setForm((f) => ({ ...f, [key]: e.target.value }))}
            />
            {hint && <p className="text-xs text-gray-500">{hint}</p>}
        </div>
    )

    const rec = data?.recommendation
    const confLabel = rec ? { low: t("Thấp", "Low"), medium: t("Trung bình", "Medium"), high: t("Cao", "High") }[rec.confidence] : ""

    return (
        <div className="flex flex-col gap-6">
            <Card className="rounded-2xl">
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-lg">
                        <Sparkles className="h-5 w-5 text-indigo-600" />
                        {t("Giả định chi phí & mục tiêu", "Cost assumptions & goals")}
                    </CardTitle>
                </CardHeader>
                <CardContent>
                    <form
                        className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4"
                        onSubmit={(e) => { e.preventDefault(); load(form) }}
                    >
                        {field("costElectric", t("Giá vốn điện (đ/kWh)", "Electricity cost (VND/kWh)"), t("Giá bạn trả cho nhà cung cấp", "What you pay the provider"))}
                        {field("costWater", t("Giá vốn nước (đ/m³)", "Water cost (VND/m³)"))}
                        {field("fixedCostPerRoom", t("Chi phí cố định/phòng/tháng (đ)", "Fixed cost/room/month (VND)"), t("Sửa chữa, khấu hao, internet...", "Repairs, depreciation, internet..."))}
                        {field("costGrowthPct", t("Chi phí tăng mỗi năm (%)", "Annual cost growth (%)"))}
                        {field("targetMarginPct", t("Biên lợi nhuận tối thiểu (%)", "Minimum margin (%)"), t("Dưới mức này sẽ cảnh báo tăng giá", "Below this, a raise is suggested"))}
                        {field("maxIncreasePct", t("Trần tăng mỗi lần (%)", "Max increase per step (%)"), t("Giữ chân khách thuê", "To retain tenants"))}
                        {field("gapThresholdPct", t("Ngưỡng lệch giá thị trường (%)", "Market gap threshold (%)"), t("Lệch từ mức này mới đề xuất tăng/giảm", "Suggest changes only beyond this gap"))}
                        {field("horizon", t("Số tháng dự báo", "Forecast months"), t("3 đến 18", "3 to 18"))}
                        {field("costGarbage", t("Chi phí rác/phòng/tháng (đ)", "Garbage cost/room/month"), t("Để trống nếu chưa biết", "Leave blank if unknown"))}
                        {field("costWifi", t("Chi phí wifi/phòng/tháng (đ)", "Wifi cost/room/month"))}
                        {field("costCable", t("Chi phí truyền hình cáp/phòng/tháng (đ)", "Cable TV cost/room/month"))}
                        {field("costOther", t("Chi phí dịch vụ khác/phòng/tháng (đ)", "Other service cost/room/month"))}
                        <div className="flex items-end">
                            <Button type="submit" disabled={loading} className="w-full gap-2">
                                <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
                                {t("Tính lại", "Recalculate")}
                            </Button>
                        </div>
                    </form>
                </CardContent>
            </Card>

            {error && (
                <div role="alert" className="flex items-center gap-2 rounded-xl border border-red-200 bg-red-50 p-4 text-sm text-red-700">
                    <AlertTriangle className="h-4 w-4" /> {error}
                </div>
            )}

            {loading && !data && (
                <div className="flex h-48 items-center justify-center gap-3 text-gray-600">
                    <div className="h-6 w-6 animate-spin rounded-full border-4 border-blue-500 border-t-transparent" />
                    {t("AI đang phân tích...", "AI is analyzing...")}
                </div>
            )}

            {data && rec && chart && (
                <>
                    {/* Gợi ý */}
                    <Card className={`rounded-2xl border-2 ${rec.action === "raise" ? "border-amber-300 bg-amber-50/50" : rec.action === "hold" ? "border-emerald-300 bg-emerald-50/50" : "border-gray-200"}`}>
                        <CardHeader>
                            <CardTitle className="flex flex-wrap items-center gap-2 text-lg">
                                {rec.action === "raise" ? <TrendingUp className="h-5 w-5 text-amber-600" /> : <ShieldCheck className="h-5 w-5 text-emerald-600" />}
                                {rec.action === "raise" && t("Nên tăng giá phòng", "Raise the rent")}
                                {rec.action === "hold" && t("Chưa cần tăng giá", "No rent increase needed yet")}
                                {rec.action === "insufficient_data" && t("Chưa đủ dữ liệu", "Not enough data")}
                                <span className="ml-auto text-xs font-normal text-gray-500">
                                    {t("Độ tin cậy", "Confidence")}: {confLabel} · {data.occupiedRooms} {t("phòng đang thuê", "occupied rooms")}
                                </span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-4">
                            {rec.action === "raise" && (
                                <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
                                    <div className="rounded-xl bg-white p-4 shadow-sm">
                                        <div className="flex items-center gap-1 text-xs text-gray-500"><CalendarClock className="h-3.5 w-3.5" />{t("Cột mốc tăng giá", "Raise milestone")}</div>
                                        <div className="mt-1 text-2xl font-bold text-gray-900">{rec.milestoneMonth}</div>
                                        <div className="text-xs text-gray-500">
                                            {rec.contractsExpiringAtMilestone > 0
                                                ? t(`${rec.contractsExpiringAtMilestone} hợp đồng hết hạn tháng này`, `${rec.contractsExpiringAtMilestone} contracts expire this month`)
                                                : t(`Biên lợi nhuận dưới mục tiêu từ ${rec.triggerMonth}`, `Margin below target from ${rec.triggerMonth}`)}
                                        </div>
                                    </div>
                                    <div className="rounded-xl bg-white p-4 shadow-sm">
                                        <div className="text-xs text-gray-500">{t("Giá phòng gợi ý (trung bình)", "Suggested rent (average)")}</div>
                                        <div className="mt-1 text-2xl font-bold text-gray-900">{vnd(rec.suggestedRent ?? 0)}</div>
                                        <div className="text-xs text-gray-500">
                                            {t("Hiện tại", "Now")} {vnd(rec.currentRent)} · +{pctFmt(rec.increasePct ?? 0)}
                                        </div>
                                    </div>
                                    <div className="rounded-xl bg-white p-4 shadow-sm">
                                        <div className="text-xs text-gray-500">{t("Tổng hóa đơn khách tăng", "Tenant bill increase")}</div>
                                        <div className="mt-1 text-2xl font-bold text-gray-900">+{pctFmt(rec.tenantBillIncreasePct ?? 0)}</div>
                                        <div className="text-xs text-gray-500">{t("Gồm tiền phòng và điện nước", "Rent plus utilities")}</div>
                                    </div>
                                </div>
                            )}

                            {rec.action !== "insufficient_data" && (rec.breakEvenRent !== null || rec.marketRent !== null) && (
                                <div className="flex flex-wrap gap-x-6 gap-y-1 text-sm text-gray-700">
                                    {rec.breakEvenRent !== null && (
                                        <span>{t("Giá hòa vốn", "Break-even rent")}: <b>{vnd(rec.breakEvenRent)}</b></span>
                                    )}
                                    {rec.requiredRent !== null && (
                                        <span>{t("Giá đạt biên mục tiêu", "Rent for target margin")}: <b>{vnd(rec.requiredRent)}</b></span>
                                    )}
                                    {rec.marketRent !== null && (
                                        <span>
                                            {t("Giá thị trường ước lượng", "Estimated market rent")}: <b>{vnd(rec.marketRent)}</b>
                                            {rec.marketGapPct !== null && ` (${rec.marketGapPct >= 0 ? "+" : ""}${pctFmt(rec.marketGapPct)})`}
                                        </span>
                                    )}
                                </div>
                            )}

                            {rec.steps.length > 0 && (
                                <ol className="space-y-2">
                                    {rec.steps.map((s, i) => (
                                        <li key={s.month} className="flex flex-wrap items-center gap-2 rounded-lg bg-white px-4 py-2 text-sm shadow-sm">
                                            <span className="font-semibold text-indigo-700">{t("Đợt", "Step")} {i + 1}</span>
                                            <span>{s.month}</span>
                                            <span className="font-medium">{vnd(s.rent)}</span>
                                            <span className="text-gray-500">(+{pctFmt(s.increasePct)})</span>
                                        </li>
                                    ))}
                                </ol>
                            )}

                            {(rec.suggestedElectricPrice || rec.suggestedWaterPrice) && (
                                <div className="rounded-lg bg-white px-4 py-3 text-sm shadow-sm">
                                    <div className="font-semibold text-gray-800">{t("Đơn giá dịch vụ nên điều chỉnh", "Service prices to adjust")}</div>
                                    <ul className="mt-1 list-disc pl-5 text-gray-700">
                                        {rec.suggestedElectricPrice && <li>{t("Điện", "Electricity")}: {vnd(data.current.electricPrice)} → {vnd(rec.suggestedElectricPrice)}/kWh</li>}
                                        {rec.suggestedWaterPrice && <li>{t("Nước", "Water")}: {vnd(data.current.waterPrice)} → {vnd(rec.suggestedWaterPrice)}/m³</li>}
                                    </ul>
                                    <p className="mt-1 text-xs text-gray-500">{t("Mức này bằng đúng giá vốn hiện tại bạn nhập. Không thu điện nước cao hơn giá mua vào hay trái quy định.", "Equal to the current cost you entered. Never charge utilities above purchase price or against regulations.")}</p>
                                </div>
                            )}

                            {rec.reasons.length > 0 && (
                                <ul className="list-disc space-y-1 pl-5 text-sm text-gray-700">
                                    {rec.reasons.map((r) => <li key={r}>{reasonText(r)}</li>)}
                                </ul>
                            )}

                            {data.narrative && (
                                <div className="rounded-lg border border-indigo-100 bg-indigo-50 p-4 text-sm leading-relaxed text-gray-800">
                                    <div className="mb-1 flex items-center gap-1 font-semibold text-indigo-700"><Sparkles className="h-4 w-4" />{t("Giải thích của AI", "AI explanation")}</div>
                                    {data.narrative}
                                </div>
                            )}
                        </CardContent>
                    </Card>

                    {/* Biểu đồ */}
                    {data.history.length === 0 && data.forecast.length === 0 ? (
                        <p className="text-center text-gray-500">{t("Chưa có hóa đơn hoặc chỉ số điện nước để vẽ biểu đồ.", "No invoices or readings to chart yet.")}</p>
                    ) : (
                        <div className="grid grid-cols-1 gap-6 xl:grid-cols-2">
                            <Card className="rounded-2xl">
                                <CardHeader><CardTitle className="text-base">{t("Giá phòng trung bình", "Average rent")}</CardTitle></CardHeader>
                                <CardContent>
                                    <AiLineChart
                                        title={t("Giá phòng trung bình", "Average rent")}
                                        categories={chart.months}
                                        markerIndex={chart.marker}
                                        markerLabel={t("Cột mốc", "Milestone")}
                                        format={vnd}
                                        axisFormat={compact}
                                        series={[
                                            { key: "rent", label: t("Thực tế (hóa đơn)", "Actual (invoices)"), color: "#2563eb", values: chart.rentHist },
                                            { key: "plan", label: t("Kế hoạch gợi ý", "Suggested plan"), color: "#f59e0b", values: chart.rentPlan, dashed: true },
                                        ]}
                                    />
                                </CardContent>
                            </Card>
                            <Card className="rounded-2xl">
                                <CardHeader><CardTitle className="text-base">{t("Đơn giá dịch vụ", "Service prices")}</CardTitle></CardHeader>
                                <CardContent>
                                    <AiLineChart
                                        title={t("Đơn giá điện nước", "Electricity and water prices")}
                                        categories={chart.months}
                                        format={vnd}
                                        axisFormat={compact}
                                        series={[
                                            { key: "e", label: t("Điện (đ/kWh)", "Electricity"), color: "#eab308", values: chart.elecHist },
                                            { key: "en", label: t("Điện hiện hành", "Electricity (current)"), color: "#eab308", values: chart.elecNow, dashed: true },
                                            { key: "w", label: t("Nước (đ/m³)", "Water"), color: "#0891b2", values: chart.waterHist },
                                            { key: "wn", label: t("Nước hiện hành", "Water (current)"), color: "#0891b2", values: chart.waterNow, dashed: true },
                                        ]}
                                    />
                                </CardContent>
                            </Card>
                            <Card className="rounded-2xl">
                                <CardHeader><CardTitle className="text-base">{t("Tiêu thụ điện mỗi phòng (kWh)", "Electricity per room (kWh)")}</CardTitle></CardHeader>
                                <CardContent>
                                    <AiLineChart
                                        title={t("Tiêu thụ điện và dự đoán", "Electricity consumption and forecast")}
                                        categories={chart.months}
                                        format={(v) => `${num(v)} kWh`}
                                        axisFormat={num}
                                        band={{ lower: chart.kwhLow, upper: chart.kwhHigh, color: "#eab308" }}
                                        series={[
                                            { key: "a", label: t("Thực tế", "Actual"), color: "#eab308", values: chart.kwhHist },
                                            ...(chart.hasPartial ? [{ key: "p", label: t("Tháng chưa đủ chỉ số", "Incomplete month"), color: "#9ca3af", values: chart.kwhPartial }] : []),
                                            { key: "f", label: t("Dự đoán", "Forecast"), color: "#ca8a04", values: chart.kwhFc, dashed: true },
                                        ]}
                                    />
                                </CardContent>
                            </Card>
                            <Card className="rounded-2xl">
                                <CardHeader><CardTitle className="text-base">{t("Tiêu thụ nước mỗi phòng (m³)", "Water per room (m³)")}</CardTitle></CardHeader>
                                <CardContent>
                                    <AiLineChart
                                        title={t("Tiêu thụ nước và dự đoán", "Water consumption and forecast")}
                                        categories={chart.months}
                                        format={(v) => `${num(v)} m³`}
                                        axisFormat={num}
                                        band={{ lower: chart.m3Low, upper: chart.m3High, color: "#0891b2" }}
                                        series={[
                                            { key: "a", label: t("Thực tế", "Actual"), color: "#0891b2", values: chart.m3Hist },
                                            ...(chart.hasPartial ? [{ key: "p", label: t("Tháng chưa đủ chỉ số", "Incomplete month"), color: "#9ca3af", values: chart.m3Partial }] : []),
                                            { key: "f", label: t("Dự đoán", "Forecast"), color: "#0e7490", values: chart.m3Fc, dashed: true },
                                        ]}
                                    />
                                </CardContent>
                            </Card>
                            <Card className="rounded-2xl xl:col-span-2">
                                <CardHeader><CardTitle className="text-base">{t("Biên lợi nhuận mỗi phòng dự kiến (%)", "Projected margin per room (%)")}</CardTitle></CardHeader>
                                <CardContent>
                                    <AiLineChart
                                        title={t("Biên lợi nhuận dự kiến", "Projected margin")}
                                        categories={chart.months}
                                        markerIndex={chart.marker}
                                        markerLabel={t("Cột mốc", "Milestone")}
                                        format={pctFmt}
                                        axisFormat={(v) => `${Math.round(v)}%`}
                                        series={[
                                            { key: "no", label: t("Nếu giữ nguyên giá", "Keep current rent"), color: "#dc2626", values: chart.marginNo },
                                            { key: "plan", label: t("Theo kế hoạch gợi ý", "Following the plan"), color: "#16a34a", values: chart.marginPlan },
                                            { key: "target", label: t("Mục tiêu", "Target"), color: "#6b7280", values: chart.target, dashed: true },
                                        ]}
                                    />
                                </CardContent>
                            </Card>
                        </div>
                    )}

                    {data.forecast.length > 0 && (
                        <Card className="rounded-2xl">
                            <CardHeader><CardTitle className="text-base">{t("Chi tiết dự báo mỗi phòng", "Forecast per room")}</CardTitle></CardHeader>
                            <CardContent className="overflow-x-auto">
                                <table className="w-full min-w-[720px] text-sm">
                                    <thead>
                                        <tr className="border-b text-left text-gray-500">
                                            <th className="py-2 pr-3 font-medium">{t("Tháng", "Month")}</th>
                                            <th className="py-2 pr-3 text-right font-medium">kWh</th>
                                            <th className="py-2 pr-3 text-right font-medium">m³</th>
                                            <th className="py-2 pr-3 text-right font-medium">{t("Doanh thu", "Revenue")}</th>
                                            <th className="py-2 pr-3 text-right font-medium">{t("Chi phí", "Cost")}</th>
                                            <th className="py-2 pr-3 text-right font-medium">{t("Lợi nhuận", "Margin")}</th>
                                            <th className="py-2 pr-3 text-right font-medium">{t("Giá phòng kế hoạch", "Planned rent")}</th>
                                            <th className="py-2 text-right font-medium">{t("Biên sau kế hoạch", "Margin after plan")}</th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {data.forecast.map((f) => (
                                            <tr key={f.month} className={`border-b last:border-0 ${f.month === rec.milestoneMonth ? "bg-amber-50" : ""}`}>
                                                <td className="py-2 pr-3 font-medium">{f.month}</td>
                                                <td className="py-2 pr-3 text-right">{num(f.kwh)}</td>
                                                <td className="py-2 pr-3 text-right">{num(f.m3)}</td>
                                                <td className="py-2 pr-3 text-right">{vnd(f.revenue)}</td>
                                                <td className="py-2 pr-3 text-right">{vnd(f.cost)}</td>
                                                <td className={`py-2 pr-3 text-right ${f.margin < 0 ? "text-red-600" : ""}`}>{vnd(f.margin)} ({pctFmt(f.marginPct)})</td>
                                                <td className="py-2 pr-3 text-right">{vnd(f.plannedRent)}</td>
                                                <td className={`py-2 text-right ${f.plannedMarginPct < data.assumptions.targetMarginPct ? "text-amber-600" : "text-emerald-700"}`}>{pctFmt(f.plannedMarginPct)}</td>
                                            </tr>
                                        ))}
                                    </tbody>
                                </table>
                                <p className="mt-3 text-xs text-gray-500">
                                    {t(
                                        "Dự đoán chọn giữa xu hướng tuyến tính và trung bình bằng cách kiểm tra trên các tháng gần nhất (12 tháng chỉ số thực tế); dải mờ là khoảng tin cậy khoảng 80%. Doanh thu chỉ tính tiền phòng, điện, nước; các dịch vụ khác coi như thu hộ.",
                                        "The forecast picks between a linear trend and the mean by testing on the most recent months (12 months of readings); the shaded band is an ~80% interval. Revenue counts rent, electricity and water only; other services are treated as pass-through."
                                    )}
                                </p>
                            </CardContent>
                        </Card>
                    )}

                    <AiMarketSection data={data} language={language} />
                </>
            )}
        </div>
    )
}
