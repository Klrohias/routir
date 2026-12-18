import axios from 'axios'

export const api = axios.create({baseURL: '/api', timeout: 45000})
api.interceptors.request.use(config => {
  if (localStorage.routirToken) config.headers.Authorization = `Bearer ${localStorage.routirToken}`
  return config
})
api.interceptors.response.use(response => response, error => {
  if (error.response?.status === 401 && localStorage.routirToken) {
    localStorage.removeItem('routirToken')
    location.replace('/login')
  }
  return Promise.reject(error)
})
