"use client"

import { Building2, Lightbulb, Store, Wrench } from "lucide-react"
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card"
import type {
    AiModelKind, AiPricingResult, AiRoomAction, AiServiceKey, AiServiceSuggestion,
} from "../types/ai-pricing-types"

const vnd = (v: number) => new Intl.NumberFormat("vi-VN").format(Math.round(v)) + "đ"
const pctFmt = (v: number) => `${v >= 0 ? "+" : ""}${v.toLocaleString("vi-VN", { maximumFractionDigits: 1 })}%`

interface Props {
    data: AiPricingResult
    language: "vi" | "en"
}

/** Giá thị trường từng phòng, đề xuất dịch vụ và insight (theo notebook dự đoán giá trọ & dịch vụ). */
export default function AiMarketSection({ data, language }: Props) {
    const vi = language === "vi"
    const t = (v: string, e: string) => (vi ? v : e)
    const { market, services, insights } = data

    const modelName = (m: AiModelKind) => (m === "random_forest" ? "Random Forest" : t("Trung vị", "Median"))
    const actionLabel: Record<AiRoomAction, { text: string; cls: string }> = {
        consider_raise: { text: t("Xem xét tăng", "Consider raising"), cls: "bg-amber-100 text-amber-800" },
        hold: { text: t("Giữ giá", "Hold"), cls: "bg-gray-100 text-gray-700" },
        consider_lower_or_hold: { text: t("Xem xét giảm / giữ", "Consider lowering / hold"), cls: "bg-sky-100 text-sky-800" },
    }
    const serviceName: Record<AiServiceKey, string> = {
        garbage: t("Rác", "Garbage"),
        wifi: "Wifi",
        cable: t("Truyền hình cáp", "Cable TV"),
        other: t("Dịch vụ khác", "Other"),
    }
    const serviceRec: Record<AiServiceSuggestion["recommendation"], { text: string; cls: string }> = {
        not_priority: { text: t("Chưa ưu tiên", "Not a priority"), cls: "bg-gray-100 text-gray-700" },
        survey_optional: { text: t("Khảo sát triển khai tự chọn", "Survey as optional add-on"), cls: "bg-indigo-100 text-indigo-800" },
        enter_cost: { text: t("Nhập chi phí để đánh giá", "Enter cost to evaluate"), cls: "bg-yellow-100 text-yellow-800" },
        review_cost: { text: t("Rà soát chi phí và mức phí", "Review cost and fee"), cls: "bg-red-100 text-red-700" },
        keep: { text: t("Giữ phí, theo dõi nhu cầu", "Keep fee, monitor demand"), cls: "bg-emerald-100 text-emerald-800" },
    }

    return (
        <div className="grid grid-cols-1 gap-6">
            <Card className="rounded-2xl">
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Store className="h-5 w-5 text-indigo-600" />
                        {t("Giá thị trường ước lượng theo phòng", "Estimated market price per room")}
                    </CardTitle>
                </CardHeader>
                <CardContent className="space-y-4">
                    {!market.available || !market.evaluation ? (
                        <p className="text-sm text-gray-600">
                            {t(
                                `Chưa đủ dữ liệu để ước lượng giá thị trường: cần ít nhất ${market.minRooms} phòng (có diện tích và giá) của các chủ trọ khác trong hệ thống, hiện có ${market.trainingRooms}. Gợi ý ở trên chỉ dựa trên chi phí.`,
                                `Not enough data for a market estimate: needs at least ${market.minRooms} rooms (with area and price) from other landlords, currently ${market.trainingRooms}. The suggestion above is cost-based only.`
                            )}
                        </p>
                    ) : (
                        <>
                            <div className="overflow-x-auto">
                                <table className="w-full min-w-[480px] text-sm">
                                    <caption className="mb-2 text-left text-xs text-gray-500">
                                        {t(
                                            `Mô hình được chọn: ${modelName(market.evaluation.chosen)} · huấn luyện ${market.evaluation.trainRows} phòng, kiểm tra ${market.evaluation.testRows} phòng ${market.evaluation.groupedSplit ? "(chia theo khu trọ)" : "(chia ngẫu nhiên)"}`,
                                            `Chosen model: ${modelName(market.evaluation.chosen)} · trained on ${market.evaluation.trainRows} rooms, tested on ${market.evaluation.testRows} ${market.evaluation.groupedSplit ? "(split by property)" : "(random split)"}`
                                        )}
                                    </caption>
                                    <thead>
                                        <tr className="border-b text-left text-gray-500">
                                            <th className="py-2 pr-3 font-medium">{t("Mô hình", "Model")}</th>
                                            <th className="py-2 pr-3 text-right font-medium">MAE</th>
                                            <th className="py-2 pr-3 text-right font-medium">RMSE</th>
                                            <th className="py-2 text-right font-medium">R²</th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {market.evaluation.scores.map((s) => (
                                            <tr key={s.model} className={`border-b last:border-0 ${s.model === market.evaluation!.chosen ? "font-semibold" : ""}`}>
                                                <td className="py-2 pr-3">{modelName(s.model)}</td>
                                                <td className="py-2 pr-3 text-right">{vnd(s.mae)}</td>
                                                <td className="py-2 pr-3 text-right">{vnd(s.rmse)}</td>
                                                <td className="py-2 text-right">{s.r2.toFixed(2)}</td>
                                            </tr>
                                        ))}
                                    </tbody>
                                </table>
                            </div>

                            {market.rooms.length === 0 ? (
                                <p className="text-sm text-gray-600">{t("Bạn chưa có phòng nào có giá thuê.", "You have no rooms with a price yet.")}</p>
                            ) : (
                                <div className="overflow-x-auto">
                                    <table className="w-full min-w-[640px] text-sm">
                                        <thead>
                                            <tr className="border-b text-left text-gray-500">
                                                <th className="py-2 pr-3 font-medium">{t("Phòng", "Room")}</th>
                                                <th className="py-2 pr-3 text-right font-medium">{t("Giá hiện tại", "Current")}</th>
                                                <th className="py-2 pr-3 text-right font-medium">{t("Giá thị trường", "Market")}</th>
                                                <th className="py-2 pr-3 text-right font-medium">{t("Chênh lệch", "Gap")}</th>
                                                <th className="py-2 pr-3 font-medium">{t("Đề xuất", "Suggestion")}</th>
                                                <th className="py-2 text-right font-medium">{t("Giá gợi ý", "Suggested")}</th>
                                            </tr>
                                        </thead>
                                        <tbody>
                                            {market.rooms.map((r) => (
                                                <tr key={r.roomId} className="border-b last:border-0">
                                                    <td className="py-2 pr-3">
                                                        <span className="inline-flex items-center gap-1 font-medium">
                                                            <Building2 className="h-3.5 w-3.5 text-gray-400" aria-hidden="true" />
                                                            {r.roomName ?? `#${r.roomId}`}
                                                        </span>
                                                        <span className="ml-1 text-xs text-gray-500">
                                                            {r.hasContract ? t("(giá hợp đồng)", "(contract)") : t("(giá niêm yết)", "(listed)")}
                                                        </span>
                                                    </td>
                                                    <td className="py-2 pr-3 text-right">{vnd(r.currentPrice)}</td>
                                                    <td className="py-2 pr-3 text-right">{vnd(r.predictedPrice)}</td>
                                                    <td className={`py-2 pr-3 text-right ${r.gapPct >= 0 ? "text-emerald-700" : "text-red-600"}`}>{pctFmt(r.gapPct)}</td>
                                                    <td className="py-2 pr-3">
                                                        <span className={`rounded-full px-2 py-0.5 text-xs font-medium ${actionLabel[r.recommendation].cls}`}>
                                                            {actionLabel[r.recommendation].text}
                                                        </span>
                                                    </td>
                                                    <td className="py-2 text-right font-medium">{vnd(r.suggestedPrice)}</td>
                                                </tr>
                                            ))}
                                        </tbody>
                                    </table>
                                </div>
                            )}
                            <p className="text-xs text-gray-500">
                                {t(
                                    `Giá thị trường là giá chào thuê ước lượng từ diện tích, số khách, loại phòng, khu vực và gác lửng của phòng các chủ trọ khác, không phải giá giao dịch chắc chắn. Chỉ đề xuất khi lệch từ ${data.assumptions.gapThresholdPct}% trở lên, mỗi lần tăng tối đa ${data.assumptions.maxIncreasePct}%. Hệ thống không tự đổi giá; hãy kiểm tra hợp đồng, tỷ lệ lấp đầy và phản hồi khách thuê.`,
                                    `Market price is an estimated asking price from area, occupancy, room type, location and mezzanine of other landlords' rooms, not a guaranteed transaction price. Suggestions only apply beyond a ${data.assumptions.gapThresholdPct}% gap, with at most ${data.assumptions.maxIncreasePct}% per raise. Prices are never changed automatically; check contracts, occupancy and tenant feedback.`
                                )}
                            </p>
                        </>
                    )}
                </CardContent>
            </Card>

            <Card className="rounded-2xl">
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Wrench className="h-5 w-5 text-indigo-600" />
                        {t("Đề xuất dịch vụ", "Service suggestions")}
                    </CardTitle>
                </CardHeader>
                <CardContent className="space-y-3">
                    <div className="overflow-x-auto">
                        <table className="w-full min-w-[560px] text-sm">
                            <thead>
                                <tr className="border-b text-left text-gray-500">
                                    <th className="py-2 pr-3 font-medium">{t("Dịch vụ", "Service")}</th>
                                    <th className="py-2 pr-3 text-right font-medium">{t("Phí hiện tại", "Current fee")}</th>
                                    <th className="py-2 pr-3 text-right font-medium">{t("Chi phí", "Cost")}</th>
                                    <th className="py-2 pr-3 text-right font-medium">{t("Tỷ lệ sử dụng", "Usage rate")}</th>
                                    <th className="py-2 font-medium">{t("Đề xuất", "Suggestion")}</th>
                                </tr>
                            </thead>
                            <tbody>
                                {services.map((s) => (
                                    <tr key={s.key} className="border-b last:border-0">
                                        <td className="py-2 pr-3 font-medium">{serviceName[s.key]}</td>
                                        <td className="py-2 pr-3 text-right">{vnd(s.currentFee)}</td>
                                        <td className="py-2 pr-3 text-right">{s.cost === null ? "—" : vnd(s.cost)}</td>
                                        <td className="py-2 pr-3 text-right">{s.demand === null ? "—" : `${Math.round(s.demand * 100)}%`}</td>
                                        <td className="py-2">
                                            <span className={`rounded-full px-2 py-0.5 text-xs font-medium ${serviceRec[s.recommendation].cls}`}>
                                                {serviceRec[s.recommendation].text}
                                            </span>
                                        </td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                    <p className="text-xs text-gray-500">
                        {t(
                            "Tỷ lệ sử dụng là phần trăm hợp đồng đang hiệu lực có đăng ký dịch vụ, dùng thay cho khảo sát nhu cầu; dưới 50% thì chưa ưu tiên. Dịch vụ tùy chọn phải minh bạch và có sự đồng ý của khách, không thu phí bắt buộc trái quy định.",
                            "Usage rate is the share of active contracts subscribed to the service, used in place of a demand survey; below 50% it is not a priority. Optional services must be transparent and agreed by tenants; no mandatory fees against regulations."
                        )}
                    </p>
                </CardContent>
            </Card>

            {insights.length > 0 && (
                <Card className="rounded-2xl">
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Lightbulb className="h-5 w-5 text-amber-500" />
                            {t("Insight từ dữ liệu", "Data insights")}
                        </CardTitle>
                    </CardHeader>
                    <CardContent>
                        <ul className="list-disc space-y-1 pl-5 text-sm text-gray-700">
                            {insights.map((s) => <li key={s}>{s}</li>)}
                        </ul>
                        <p className="mt-2 text-xs text-gray-500">
                            {t("Các insight được tạo từ kết quả tính toán thực tế, chỉ là tín hiệu để bạn xem xét.", "Insights are generated from the actual results and are only signals for your review.")}
                        </p>
                    </CardContent>
                </Card>
            )}
        </div>
    )
}
