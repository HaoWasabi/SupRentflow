"use client"

import Link from "next/link"
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu"
import { useLanguageStore } from "@/zustand/language-tranlator"
import { CircleUser, LogOut,  SquareUserRound } from "lucide-react"
import { useTaiKhoanStore } from "@/zustand/taikhoan-store"
import { useCallback } from "react"
import { useRouter } from "next/navigation"
import { logout } from "../api/api-quan-ly-tai-khoan"


export default function ProfileIconMenu() {

    const router = useRouter()
    const { clearTaiKhoan} = useTaiKhoanStore()
    const {language} = useLanguageStore()

    const handleLogout = useCallback(async () => {
        try {
            
            // Clear all authentication data
            await logout();
            
            // Clear the Zustand store
            clearTaiKhoan();
            
            // Redirect to login page
            router.push('/login-page');
        } catch (error) {
            console.error('❌ Error during logout:', error);
            // Still clear local state and redirect even if logout fails
            clearTaiKhoan();
            router.push('/login-page');
        }
    }, [clearTaiKhoan, router])

    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <button
                    type="button"
                    aria-label={language === 'vi' ? 'Menu tài khoản' : 'Account menu'}
                    className="p-2 pointer-coarse:p-2.5 rounded-md transition-colors hover:bg-muted"
                >
                    <CircleUser className="h-6 w-6 text-blue-600" aria-hidden="true" />
                </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
                <DropdownMenuItem asChild>
                    <Link href="/user-profile" className="flex items-center gap-2 pointer-coarse:min-h-11">
                        <SquareUserRound className="w-4 h-4" aria-hidden="true" />
                        {language === 'vi' ? "Thông tin cá nhân" : 'User Profile'}
                    </Link>
                </DropdownMenuItem>
                <DropdownMenuSeparator />
                <DropdownMenuItem
                    onSelect={() => { void handleLogout() }}
                    className="flex items-center gap-2 pointer-coarse:min-h-11"
                >
                    <LogOut className="w-4 h-4" aria-hidden="true" />
                    {language === 'vi' ? "Đăng xuất" : 'Log Out'}
                </DropdownMenuItem>
            </DropdownMenuContent>
        </DropdownMenu>
    )
}