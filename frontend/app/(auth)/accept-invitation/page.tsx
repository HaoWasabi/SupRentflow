"use client";

import { useEffect, useState } from "react";
import { useRouter } from "next/navigation";
import { Building2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { validatePassword } from "@/utils/auth-validation";
import { useLanguageStore } from "@/zustand/language-tranlator";
import { workspaceApi } from "@/module/QuanLyWorkspace/api/workspace-api";

type Preview = { email: string; workspaceName: string; roleName: string; expiresAt: string };

/** Đọc token từ URL fragment (#token=...) để token không bị gửi lên máy chủ web hay lộ qua Referer. */
function readToken(): string {
    if (typeof window === "undefined") return "";
    const hash = new URLSearchParams(window.location.hash.replace(/^#/, ""));
    return hash.get("token") ?? "";
}

export default function AcceptInvitationPage() {
    const router = useRouter();
    const { language } = useLanguageStore();
    const t = (vi: string, en: string) => (language === "vi" ? vi : en);

    const [token, setToken] = useState("");
    const [preview, setPreview] = useState<Preview | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [loading, setLoading] = useState(true);
    const [submitting, setSubmitting] = useState(false);
    const [done, setDone] = useState(false);
    const [form, setForm] = useState({ hoTen: "", dienThoai: "", matKhau: "", xacNhan: "" });

    useEffect(() => {
        const tk = readToken();
        setToken(tk);
        // Xóa token khỏi thanh địa chỉ sau khi đọc.
        if (tk) window.history.replaceState(null, "", window.location.pathname);
        if (!tk) {
            setError("Lời mời không hợp lệ hoặc đã hết hạn");
            setLoading(false);
            return;
        }
        workspaceApi
            .invitationPreview(tk)
            .then(setPreview)
            .catch((e: Error) => setError(e.message))
            .finally(() => setLoading(false));
    }, []);

    const submit = async (e: React.FormEvent) => {
        e.preventDefault();
        setError(null);
        if (!validatePassword(form.matKhau)) {
            setError(t(
                "Mật khẩu phải có ít nhất 10 ký tự, gồm chữ cái và số",
                "Password must be at least 10 characters and include letters and numbers",
            ));
            return;
        }
        if (form.matKhau !== form.xacNhan) {
            setError(t("Mật khẩu xác nhận không khớp", "Passwords do not match"));
            return;
        }
        setSubmitting(true);
        try {
            await workspaceApi.acceptInvitation(token, form.matKhau, form.hoTen, form.dienThoai);
            setDone(true);
            setTimeout(() => router.push("/login-page"), 1500);
        } catch (err) {
            setError((err as Error).message);
        } finally {
            setSubmitting(false);
        }
    };

    return (
        <div className="min-h-screen bg-gradient-to-br from-blue-50 to-indigo-100 p-4 flex flex-col items-center justify-center">
            <div className="text-center mb-8">
                <div className="flex items-center justify-center mb-4">
                    <Building2 className="h-12 w-12 text-blue-600" aria-hidden="true" />
                </div>
                <h1 className="text-2xl font-bold text-gray-900">SoTroOnline</h1>
            </div>

            <Card className="shadow-lg w-80 sm:min-w-md">
                <CardHeader>
                    <CardTitle className="text-2xl font-semibold text-center">
                        {t("Nhận lời mời", "Accept invitation")}
                    </CardTitle>
                    {preview && (
                        <CardDescription className="text-center">
                            {t("Tham gia", "Join")} <strong>{preview.workspaceName}</strong> {t("với vai trò", "as")}{" "}
                            <strong>{preview.roleName}</strong>
                        </CardDescription>
                    )}
                </CardHeader>

                {loading ? (
                    <CardContent>{t("Đang kiểm tra lời mời...", "Checking invitation...")}</CardContent>
                ) : done ? (
                    <CardContent className="text-green-700" role="status">
                        {t("Tạo tài khoản thành công. Đang chuyển tới trang đăng nhập...", "Account created. Redirecting to sign in...")}
                    </CardContent>
                ) : !preview ? (
                    <CardContent className="text-red-600" role="alert">{error}</CardContent>
                ) : (
                    <form onSubmit={submit}>
                        <CardContent className="space-y-4">
                            <div className="space-y-2">
                                <Label htmlFor="email">Email</Label>
                                <Input id="email" value={preview.email} disabled readOnly />
                            </div>
                            <div className="space-y-2">
                                <Label htmlFor="hoTen">{t("Họ tên", "Full name")}</Label>
                                <Input id="hoTen" value={form.hoTen} required
                                    onChange={(e) => setForm({ ...form, hoTen: e.target.value })} />
                            </div>
                            <div className="space-y-2">
                                <Label htmlFor="dienThoai">{t("Điện thoại", "Phone")}</Label>
                                <Input id="dienThoai" value={form.dienThoai}
                                    onChange={(e) => setForm({ ...form, dienThoai: e.target.value })} />
                            </div>
                            <div className="space-y-2">
                                <Label htmlFor="matKhau">{t("Mật khẩu", "Password")}</Label>
                                <Input id="matKhau" type="password" value={form.matKhau} required autoComplete="new-password"
                                    onChange={(e) => setForm({ ...form, matKhau: e.target.value })} />
                            </div>
                            <div className="space-y-2">
                                <Label htmlFor="xacNhan">{t("Xác nhận mật khẩu", "Confirm password")}</Label>
                                <Input id="xacNhan" type="password" value={form.xacNhan} required autoComplete="new-password"
                                    onChange={(e) => setForm({ ...form, xacNhan: e.target.value })} />
                            </div>
                            {error && <p className="text-sm text-red-600" role="alert">{error}</p>}
                        </CardContent>
                        <CardFooter className="pt-4">
                            <Button type="submit" disabled={submitting} className="w-full bg-blue-500 hover:bg-blue-600">
                                {submitting ? t("Đang xử lý...", "Processing...") : t("Tạo tài khoản", "Create account")}
                            </Button>
                        </CardFooter>
                    </form>
                )}
            </Card>
        </div>
    );
}
