'use client';

import { useState } from 'react';
import Link from 'next/link';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Eye, EyeOff } from 'lucide-react';
import { useLanguageStore } from '@/zustand/language-tranlator';
import { useToast } from '@/hook/useToast';
import { Toast, ToastContainer } from '@/components/toast';
import {
    validateAddress, validateCccd, validateDateOfBirth, validateEmail,
    validatePassword, validatePhone,
} from '@/utils/auth-validation';
import { signUpApi, login } from '@/module/QuanLyTaiKhoan/api/api-quan-ly-tai-khoan';
import { useRouter } from 'next/navigation';
import { useTaiKhoanStore } from '@/zustand/taikhoan-store';

interface TaiKhoan {
    maTaiKhoan: number;
    maCanCuoc: string;
    email: string;
    hoTen: string;
    dienThoai: string;
    thuongTru: string;
    ngaySinh: string;
    trangThai: "hoatDong" | "biKhoa";
}

type FieldName = 'name' | 'email' | 'cccd' | 'phone' | 'address' | 'dateOfBirth' | 'password' | 'confirmPassword';
type FormValues = Record<FieldName, string>;
type FormErrors = Partial<Record<FieldName, string>>;

const EMPTY: FormValues = {
    name: '', email: '', cccd: '', phone: '', address: '',
    dateOfBirth: '', password: '', confirmPassword: '',
};

function passwordStrength(pw: string): 0 | 1 | 2 | 3 {
    if (!pw) return 0;
    let score = 0;
    if (pw.length >= 10) score++;
    if (/[a-zA-Z]/.test(pw) && /\d/.test(pw)) score++;
    if (/[^a-zA-Z0-9]/.test(pw) && pw.length >= 12) score++;
    return score as 0 | 1 | 2 | 3;
}

export default function SignUpForm() {
    const router = useRouter();
    const { setTaiKhoan } = useTaiKhoanStore();
    const { language } = useLanguageStore();
    const vi = language === 'vi';
    const { toast, showError, showSuccess, removeToast } = useToast();

    const [values, setValues] = useState<FormValues>(EMPTY);
    const [errors, setErrors] = useState<FormErrors>({});
    const [showPassword, setShowPassword] = useState(false);
    const [showConfirmPassword, setShowConfirmPassword] = useState(false);
    const [isSubmitting, setIsSubmitting] = useState(false);

    const validateField = (field: FieldName, v: FormValues): string | undefined => {
        const value = v[field].trim();
        if (field !== 'password' && field !== 'confirmPassword' && !value) {
            return vi ? 'Trường này là bắt buộc' : 'This field is required';
        }
        switch (field) {
            case 'email':
                return validateEmail(value) ? undefined : (vi ? 'Email không hợp lệ' : 'Invalid email');
            case 'cccd':
                return validateCccd(value) ? undefined : (vi ? 'CCCD phải gồm đúng 12 chữ số' : 'ID number must be exactly 12 digits');
            case 'phone':
                return validatePhone(value) ? undefined : (vi ? 'Số điện thoại gồm 10 chữ số, bắt đầu bằng 0' : 'Phone must be 10 digits starting with 0');
            case 'address':
                return validateAddress(value) ? undefined : (vi ? 'Địa chỉ không hợp lệ' : 'Invalid address');
            case 'dateOfBirth':
                return validateDateOfBirth(new Date(value)) ? undefined : (vi ? 'Ngày sinh phải trước hôm nay' : 'Date of birth must be in the past');
            case 'password':
                if (!v.password) return vi ? 'Trường này là bắt buộc' : 'This field is required';
                return validatePassword(v.password) ? undefined : (vi ? 'Mật khẩu tối thiểu 10 ký tự, gồm chữ và số' : 'At least 10 characters, with letters and numbers');
            case 'confirmPassword':
                if (!v.confirmPassword) return vi ? 'Trường này là bắt buộc' : 'This field is required';
                return v.password === v.confirmPassword ? undefined : (vi ? 'Mật khẩu không khớp' : 'Passwords do not match');
            default:
                return undefined;
        }
    };

    const handleChange = (field: FieldName) => (e: React.ChangeEvent<HTMLInputElement>) => {
        const next = { ...values, [field]: e.target.value };
        setValues(next);
        // Xóa lỗi của ô đang sửa; kiểm tra lại ô xác nhận khi mật khẩu đổi
        setErrors((prev) => {
            const copy = { ...prev };
            delete copy[field];
            if (field === 'password' && prev.confirmPassword && next.confirmPassword) {
                const err = validateField('confirmPassword', next);
                if (err) copy.confirmPassword = err; else delete copy.confirmPassword;
            }
            return copy;
        });
    };

    const handleBlur = (field: FieldName) => () => {
        if (!values[field]) return;
        const err = validateField(field, values);
        setErrors((prev) => ({ ...prev, [field]: err }));
    };

    const handleSubmit = async (e: React.FormEvent) => {
        e.preventDefault();
        if (isSubmitting) return;

        const fields = Object.keys(EMPTY) as FieldName[];
        const newErrors: FormErrors = {};
        for (const f of fields) {
            const err = validateField(f, values);
            if (err) newErrors[f] = err;
        }
        setErrors(newErrors);
        const firstInvalid = fields.find((f) => newErrors[f]);
        if (firstInvalid) {
            document.getElementById(firstInvalid)?.focus();
            return;
        }

        setIsSubmitting(true);
        const { name, email, cccd, phone, address, dateOfBirth, password } = values;

        try {
            const response = await signUpApi(
                email.trim(), cccd.trim(), password, name.trim(), phone.trim(),
                address.trim(), new Date(dateOfBirth), 'hoatDong'
            );

            if (response.status === 'success') {
                showSuccess(vi ? 'Đăng ký thành công' : 'Registration successful');

                try {
                    const loginResponse = await login(email.trim(), password);
                    if (loginResponse.status === 'success' && loginResponse.data?.taiKhoanDTO) {
                        setTaiKhoan(loginResponse.data.taiKhoanDTO);
                        setTimeout(() => { setIsSubmitting(false); router.push('/'); }, 500);
                    } else {
                        setTaiKhoan(response.user as TaiKhoan);
                        setTimeout(() => { setIsSubmitting(false); router.push('/login-page'); }, 1000);
                    }
                } catch {
                    setTimeout(() => { setIsSubmitting(false); router.push('/login-page'); }, 1000);
                }
            } else {
                const known: Record<string, string> = {
                    'Account with this email is already exist!': 'Tài khoản với email này đã tồn tại!',
                    'Error JSON format': 'Định dạng JSON không hợp lệ',
                    'Internal server error': 'Lỗi máy chủ nội bộ',
                };
                const message = response.message
                    ? (vi ? (known[response.message] ?? response.message) : response.message)
                    : (vi ? 'Đăng ký thất bại' : 'Registration failed');
                setIsSubmitting(false);
                showError(message);
            }
        } catch {
            setIsSubmitting(false);
            showError(vi ? 'Có lỗi xảy ra khi đăng ký' : 'An error occurred during registration');
        }
    };

    const strength = passwordStrength(values.password);
    const strengthLabel = vi
        ? ['', 'Yếu', 'Trung bình', 'Mạnh'][strength]
        : ['', 'Weak', 'Fair', 'Strong'][strength];
    const strengthColor = ['', 'bg-red-500', 'bg-yellow-500', 'bg-green-500'][strength];

    const field = (
        id: FieldName,
        label: string,
        props: React.ComponentProps<typeof Input>
    ) => (
        <div className="space-y-2">
            <Label htmlFor={id}>{label}</Label>
            <Input
                id={id}
                name={id}
                value={values[id]}
                onChange={handleChange(id)}
                onBlur={handleBlur(id)}
                aria-invalid={!!errors[id]}
                aria-describedby={errors[id] ? `${id}-error` : undefined}
                disabled={isSubmitting}
                required
                {...props}
            />
            {errors[id] && (
                <p id={`${id}-error`} role="alert" className="text-sm text-red-600">{errors[id]}</p>
            )}
        </div>
    );

    const passwordField = (
        id: 'password' | 'confirmPassword',
        label: string,
        visible: boolean,
        toggle: () => void,
        placeholder: string
    ) => (
        <div className="space-y-2">
            <Label htmlFor={id}>{label}</Label>
            <div className="relative">
                <Input
                    id={id}
                    name={id}
                    type={visible ? 'text' : 'password'}
                    autoComplete="new-password"
                    placeholder={placeholder}
                    value={values[id]}
                    onChange={handleChange(id)}
                    onBlur={handleBlur(id)}
                    aria-invalid={!!errors[id]}
                    aria-describedby={errors[id] ? `${id}-error` : undefined}
                    disabled={isSubmitting}
                    className="pr-12"
                    required
                />
                <button
                    type="button"
                    onClick={toggle}
                    disabled={isSubmitting}
                    aria-label={visible ? (vi ? 'Ẩn mật khẩu' : 'Hide password') : (vi ? 'Hiện mật khẩu' : 'Show password')}
                    aria-pressed={visible}
                    className="absolute right-1 top-1/2 -translate-y-1/2 p-2 pointer-coarse:p-3 text-gray-500 hover:text-gray-700 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-blue-500 rounded"
                >
                    {visible ? <EyeOff className="h-4 w-4" aria-hidden="true" /> : <Eye className="h-4 w-4" aria-hidden="true" />}
                </button>
            </div>
            {errors[id] && (
                <p id={`${id}-error`} role="alert" className="text-sm text-red-600">{errors[id]}</p>
            )}
            {id === 'password' && values.password && (
                <div aria-live="polite">
                    <div className="flex gap-1" aria-hidden="true">
                        {[1, 2, 3].map((i) => (
                            <div key={i} className={`h-1 flex-1 rounded ${i <= strength ? strengthColor : 'bg-gray-200'}`} />
                        ))}
                    </div>
                    <p className="text-xs text-gray-600 mt-1">
                        {vi ? 'Độ mạnh mật khẩu: ' : 'Password strength: '}{strengthLabel || (vi ? 'Quá yếu' : 'Too weak')}
                    </p>
                </div>
            )}
        </div>
    );

    return (
        <>
            {toast && (
                <ToastContainer>
                    <Toast
                        message={toast.message}
                        type={toast.type}
                        duration={toast.duration}
                        onClose={removeToast}
                    />
                </ToastContainer>
            )}
            <Card className="shadow-lg w-full max-w-xl min-w-[288px]">
                <CardHeader>
                    <CardTitle className="text-2xl font-semibold text-center">
                        {vi ? 'Bắt đầu sử dụng' : 'Get Started'}
                    </CardTitle>
                    <CardDescription className="text-center">
                        {vi ? 'Tạo tài khoản để bắt đầu quản lý nhà trọ' : 'Create your account to start managing properties'}
                    </CardDescription>
                </CardHeader>
                <form onSubmit={handleSubmit} noValidate>
                    <CardContent className="space-y-4">
                        <div className="space-y-4 sm:space-y-0 sm:grid sm:grid-cols-2 gap-2">
                            {field('name', vi ? 'Họ và tên' : 'Full name', {
                                autoComplete: 'name',
                                placeholder: vi ? 'Nguyễn Văn A' : 'John Doe',
                            })}
                            {field('email', 'Email', {
                                type: 'email', autoComplete: 'email', inputMode: 'email',
                                placeholder: 'nguyenvana@example.com',
                            })}
                        </div>

                        <div className="space-y-4 sm:space-y-0 sm:grid sm:grid-cols-2 gap-2">
                            {field('cccd', vi ? 'CCCD' : 'ID number (CCCD)', {
                                type: 'text', inputMode: 'numeric', maxLength: 12, autoComplete: 'off',
                                placeholder: vi ? '12 chữ số' : '12 digits',
                            })}
                            {field('phone', vi ? 'Số điện thoại' : 'Phone number', {
                                type: 'tel', inputMode: 'tel', autoComplete: 'tel', maxLength: 10,
                                placeholder: '0912345678',
                            })}
                        </div>

                        <div className="space-y-4 sm:space-y-0 sm:grid sm:grid-cols-2 gap-2">
                            {field('address', vi ? 'Địa chỉ thường trú' : 'Address', {
                                type: 'text', autoComplete: 'street-address',
                                placeholder: vi ? '123 An Dương Vương' : '123 Example Street',
                            })}
                            {field('dateOfBirth', vi ? 'Ngày sinh' : 'Date of birth', {
                                type: 'date', autoComplete: 'bday',
                                max: new Date().toISOString().split('T')[0],
                            })}
                        </div>

                        <div className="space-y-4 sm:space-y-0 sm:grid sm:grid-cols-2 gap-2">
                            {passwordField(
                                'password', vi ? 'Mật khẩu' : 'Password',
                                showPassword, () => setShowPassword((s) => !s),
                                vi ? 'Tối thiểu 10 ký tự, gồm chữ và số' : 'Min 10 chars, letters and numbers'
                            )}
                            {passwordField(
                                'confirmPassword', vi ? 'Xác nhận mật khẩu' : 'Confirm password',
                                showConfirmPassword, () => setShowConfirmPassword((s) => !s),
                                vi ? 'Nhập lại mật khẩu' : 'Re-enter your password'
                            )}
                        </div>
                    </CardContent>

                    <CardFooter className="mt-4 flex flex-col space-y-4">
                        <Button type="submit" disabled={isSubmitting} className="w-full bg-blue-500 hover:bg-blue-600">
                            {isSubmitting
                                ? (vi ? 'Đang tạo tài khoản...' : 'Creating account...')
                                : (vi ? 'Tạo tài khoản' : 'Create Account')}
                        </Button>
                        <div className="text-center text-sm text-gray-600">
                            {vi ? 'Đã có tài khoản?' : 'Already have an account?'}{' '}
                            <Link href="/login-page" className="text-blue-600 hover:text-blue-800 font-medium">
                                {vi ? 'Đăng nhập tại đây' : 'Sign in here'}
                            </Link>
                        </div>
                    </CardFooter>
                </form>
            </Card>
        </>
    );
}
